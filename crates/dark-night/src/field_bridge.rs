//! ローカル常駐 `club-field` へ `FieldSlave` として入場する双方向共鳴ブリッジ。
//!
//! - 受信: Ladyland が Set する `ladyland.tracks` / `.pulse` / `.energy` / `.cue` を
//!   [`FieldResonanceBuffer`] へ流し込み、`sample_resonance(local_now_us)` で読む。
//! - 送出: [`OutboundSurfaceTracker`] の差分（`camera` / `ceiling` / `floor` / `.cue`）を
//!   compact JSON のまま `set_bytes` する。
//! - 未起動・切断時はエラーを連打せず 5 秒間隔で静かに再試行する。
//!
//! Action: `mem_1Ci8fp9GP8m7ArbhDKgPJd`（Epic: `mem_1Ci8fi2Qxccmv5pxCt61hn`）
//! Spec: `docs/spec/11-club-field-resonance.md` / Design: `docs/design/11-club-field-resonance.md`

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use club_field::client::FieldSlave;
use club_field::core::FieldKey;
use night_core::{
    ClubFieldTarget, ControlSurfaceState, FieldResonanceBuffer, OutboundFeedItem,
    OutboundSurfaceTracker, ResonanceInput, SpaceBlueprint, TimeUs,
};
use tokio::sync::watch;

/// 既定の `club-field` エンドポイント（IPv6 loopback）。
pub const DEFAULT_FIELD_ADDR: &str = "[::1]:7879";
pub const ENV_FIELD: &str = "DARK_NIGHT_FIELD";
pub const ENV_FIELD_ADDR: &str = "DARK_NIGHT_FIELD_ADDR";
pub const ENV_FIELD_TARGET: &str = "DARK_NIGHT_FIELD_TARGET";

const RECONNECT_RETRY_DELAY: Duration = Duration::from_secs(5);
const OUTBOUND_COALESCE_INTERVAL: Duration = Duration::from_millis(33);
const SHUTDOWN_CLEANUP_TIMEOUT: Duration = Duration::from_millis(300);

// ───────────────────────── 接続設定 ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClubFieldBridgeConfig {
    pub enabled: bool,
    pub addr: SocketAddr,
    pub target: ClubFieldTarget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldConfigResolution {
    pub config: ClubFieldBridgeConfig,
    /// 不正な環境変数値を既定へ戻したときの警告（呼び出し側が表示する）
    pub warnings: Vec<String>,
}

fn default_field_addr() -> SocketAddr {
    DEFAULT_FIELD_ADDR
        .parse()
        .expect("DEFAULT_FIELD_ADDR is a valid socket address")
}

fn env_disables(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "off" | "no"
    )
}

/// CLI ＞ 環境変数 ＞ 既定 の順で接続設定を解決する純粋関数。
pub fn resolve_field_config(
    cli_target: Option<ClubFieldTarget>,
    cli_addr: Option<SocketAddr>,
    cli_no_field: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> FieldConfigResolution {
    let mut warnings = Vec::new();
    let enabled = !cli_no_field && !env(ENV_FIELD).is_some_and(|v| env_disables(&v));

    let addr = cli_addr.unwrap_or_else(|| match env(ENV_FIELD_ADDR) {
        Some(raw) => raw.trim().parse().unwrap_or_else(|_| {
            warnings.push(format!(
                "{ENV_FIELD_ADDR}={raw:?} is not a socket address; using {DEFAULT_FIELD_ADDR}"
            ));
            default_field_addr()
        }),
        None => default_field_addr(),
    });

    let target = cli_target.unwrap_or_else(|| match env(ENV_FIELD_TARGET) {
        Some(raw) => ClubFieldTarget::parse(raw.trim()).unwrap_or_else(|err| {
            warnings.push(format!(
                "{ENV_FIELD_TARGET}={raw:?} is not a field address ({err}); using #studio"
            ));
            ClubFieldTarget::default_studio()
        }),
        None => ClubFieldTarget::default_studio(),
    });

    FieldConfigResolution {
        config: ClubFieldBridgeConfig {
            enabled,
            addr,
            target,
        },
        warnings,
    }
}

// ───────────────────────── ハンドル ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldUiNotification {
    Connected,
    Disconnected,
    SignalTick,
}

pub struct FieldBridgeHandle {
    target: ClubFieldTarget,
    shared_buffer: Arc<Mutex<Option<FieldResonanceBuffer>>>,
    connected: Arc<AtomicBool>,
    surface_tx: watch::Sender<ControlSurfaceState>,
    shutdown_tx: watch::Sender<bool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl FieldBridgeHandle {
    /// 無効（`--no-field` / `DARK_NIGHT_FIELD=0`）。バックグラウンドスレッドを起こさない。
    pub fn disabled(initial_surface: ControlSurfaceState, target: ClubFieldTarget) -> Self {
        let (surface_tx, _) = watch::channel(initial_surface);
        let (shutdown_tx, _) = watch::channel(false);
        Self {
            target,
            shared_buffer: Arc::new(Mutex::new(None)),
            connected: Arc::new(AtomicBool::new(false)),
            surface_tx,
            shutdown_tx,
            worker: None,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// 接続中の Field に音楽信号（`.energy` / `.pulse` / `ladyland.tracks` / ライブ `.cue`）があるか。
    pub fn has_musical_signal(&self) -> bool {
        self.shared_buffer
            .lock()
            .ok()
            .is_some_and(|g| g.as_ref().is_some_and(|b| b.has_musical_signal()))
    }

    pub fn target_canonical(&self) -> String {
        self.target.canonical()
    }

    pub fn publish_surface(&self, surface: &ControlSurfaceState) {
        self.surface_tx.send_replace(surface.clone());
    }

    /// `playhead_time_us` は常に `local_now_us`（未接続時は無音待機）。
    pub fn sample_resonance(&self, local_now_us: TimeUs) -> ResonanceInput {
        if let Ok(guard) = self.shared_buffer.lock()
            && let Some(buf) = guard.as_ref()
        {
            return buf.sample_at(local_now_us);
        }
        ResonanceInput {
            time_origin_us: TimeUs(0),
            playhead_time_us: local_now_us,
            ..Default::default()
        }
    }
}

impl Drop for FieldBridgeHandle {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn elapsed_time_us(boot: Instant) -> TimeUs {
    TimeUs(boot.elapsed().as_micros().min(i64::MAX as u128) as i64)
}

/// 5 秒間隔で再試行する `club-field` ブリッジを起動する。
pub fn spawn_club_field_bridge(
    addr: SocketAddr,
    target: ClubFieldTarget,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
) -> FieldBridgeHandle {
    spawn_club_field_bridge_with_retry(
        addr,
        target,
        blueprint,
        initial_surface,
        boot_instant,
        notify,
        RECONNECT_RETRY_DELAY,
    )
}

/// 再試行間隔を指定して起動する（テストで再接続を速く確かめるため）。
pub fn spawn_club_field_bridge_with_retry(
    addr: SocketAddr,
    target: ClubFieldTarget,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
    retry_delay: Duration,
) -> FieldBridgeHandle {
    let shared_buffer = Arc::new(Mutex::new(None));
    let connected = Arc::new(AtomicBool::new(false));
    let (surface_tx, surface_rx) = watch::channel(initial_surface);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let session = FieldSession {
        addr,
        key: FieldKey::new(target.owner.clone(), target.name.clone()),
        canonical: target.canonical(),
        blueprint,
        boot_instant,
        retry_delay,
        shared_buffer: Arc::clone(&shared_buffer),
        connected: Arc::clone(&connected),
        notify: Arc::new(notify),
    };

    let worker = std::thread::Builder::new()
        .name("dark-night-field".to_string())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(session.run(surface_rx, shutdown_rx));
        })
        .ok();

    FieldBridgeHandle {
        target,
        shared_buffer,
        connected,
        surface_tx,
        shutdown_tx,
        worker,
    }
}

// ───────────────────────── セッション ─────────────────────────

struct FieldSession {
    addr: SocketAddr,
    key: FieldKey,
    canonical: String,
    blueprint: SpaceBlueprint,
    boot_instant: Instant,
    retry_delay: Duration,
    shared_buffer: Arc<Mutex<Option<FieldResonanceBuffer>>>,
    connected: Arc<AtomicBool>,
    notify: Arc<dyn Fn(FieldUiNotification) + Send + Sync>,
}

/// 1 セッションの終わり方
enum SessionEnd {
    Shutdown,
    Broken,
}

impl FieldSession {
    async fn run(
        self,
        mut surface_rx: watch::Receiver<ControlSurfaceState>,
        mut shutdown_rx: watch::Receiver<bool>,
    ) {
        let mut reported_unreachable = false;
        loop {
            if *shutdown_rx.borrow() {
                break;
            }
            let joined = tokio::select! {
                j = FieldSlave::join(self.addr, &self.key) => j,
                _ = shutdown_rx.changed() => break,
            };
            let mut slave = match joined {
                Ok(slave) => slave,
                Err(err) => {
                    // 未起動の fieldd にエラーを連打しない（初回だけ静かに知らせる）
                    if !reported_unreachable {
                        reported_unreachable = true;
                        eprintln!(
                            "[field] {} @ {} not reachable ({err}); retrying quietly every {:?}",
                            self.canonical, self.addr, self.retry_delay
                        );
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(self.retry_delay) => continue,
                        _ = shutdown_rx.changed() => break,
                    }
                }
            };
            reported_unreachable = false;
            println!("[field] joined {} @ {}", self.canonical, self.addr);

            let end = self
                .drive_session(&mut slave, &mut surface_rx, &mut shutdown_rx)
                .await;

            self.connected.store(false, Ordering::Release);
            if let Ok(mut guard) = self.shared_buffer.lock() {
                *guard = None;
            }
            let _ = tokio::time::timeout(SHUTDOWN_CLEANUP_TIMEOUT, slave.leave()).await;
            match end {
                SessionEnd::Shutdown => break,
                SessionEnd::Broken => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                    (self.notify)(FieldUiNotification::Disconnected);
                    eprintln!("[field] left {} (connection lost)", self.canonical);
                    tokio::select! {
                        _ = tokio::time::sleep(self.retry_delay) => {}
                        _ = shutdown_rx.changed() => break,
                    }
                }
            }
        }
        self.connected.store(false, Ordering::Release);
    }

    async fn drive_session(
        &self,
        slave: &mut FieldSlave,
        surface_rx: &mut watch::Receiver<ControlSurfaceState>,
        shutdown_rx: &mut watch::Receiver<bool>,
    ) -> SessionEnd {
        let mut buf = FieldResonanceBuffer::new();
        let snapshot = slave.snapshot();
        buf.apply_snapshot_slots(
            snapshot
                .slots
                .into_iter()
                .map(|(slot, state)| (slot, state.rev, state.payload.to_vec())),
            elapsed_time_us(self.boot_instant),
        );
        if let Ok(mut guard) = self.shared_buffer.lock() {
            *guard = Some(buf);
        }
        self.connected.store(true, Ordering::Release);
        (self.notify)(FieldUiNotification::Connected);

        // 接続前に押された SendCue は送らない（emitted_cue_count をベースラインにする）
        let initial_surface = surface_rx.borrow_and_update().clone();
        let mut tracker =
            OutboundSurfaceTracker::with_cue_baseline(initial_surface.emitted_cue_count);
        let init_items = tracker.diff(&self.blueprint, &initial_surface);
        if !send_outbound_items(slave, init_items, shutdown_rx).await {
            return self.end_reason(shutdown_rx);
        }

        loop {
            if *shutdown_rx.borrow() {
                return SessionEnd::Shutdown;
            }
            tokio::select! {
                _ = shutdown_rx.changed() => return SessionEnd::Shutdown,
                updates = slave.changed() => {
                    let Some(updates) = updates else {
                        return SessionEnd::Broken;
                    };
                    let now_us = elapsed_time_us(self.boot_instant);
                    let mut applied = false;
                    if let Ok(mut guard) = self.shared_buffer.lock()
                        && let Some(buf) = guard.as_mut()
                    {
                        for u in &updates {
                            applied |= buf.apply_slot_update(&u.slot, u.rev, u.as_bytes(), now_us);
                        }
                    }
                    if applied {
                        (self.notify)(FieldUiNotification::SignalTick);
                    }
                }
                Ok(()) = surface_rx.changed() => {
                    let latest = surface_rx.borrow_and_update().clone();
                    let items = tracker.diff(&self.blueprint, &latest);
                    if !send_outbound_items(slave, items, shutdown_rx).await {
                        return self.end_reason(shutdown_rx);
                    }
                }
            }
        }
    }

    fn end_reason(&self, shutdown_rx: &watch::Receiver<bool>) -> SessionEnd {
        if *shutdown_rx.borrow() {
            SessionEnd::Shutdown
        } else {
            SessionEnd::Broken
        }
    }
}

/// 差分を compact JSON で `set_bytes` する。連続ノブを含むときは 33ms コアレス待機。
async fn send_outbound_items(
    slave: &FieldSlave,
    items: Vec<OutboundFeedItem>,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> bool {
    let mut had_coalesced = false;
    for item in items {
        if *shutdown_rx.borrow() {
            return false;
        }
        had_coalesced |= !item.immediate;
        let Ok(bytes) = serde_json::to_vec(&item.value) else {
            continue;
        };
        let res = tokio::select! {
            r = slave.set_bytes(&item.slot, bytes) => Some(r),
            _ = shutdown_rx.changed() => None,
        };
        match res {
            Some(Ok(_)) => {}
            Some(Err(_)) | None => return false,
        }
    }
    if had_coalesced {
        tokio::select! {
            _ = tokio::time::sleep(OUTBOUND_COALESCE_INTERVAL) => {}
            _ = shutdown_rx.changed() => return false,
        }
    }
    true
}
