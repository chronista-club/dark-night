//! ローカル常駐 `club-field` へ `FieldSlave` として入場する統一 SSOT 双方向共鳴ブリッジ。
//!
//! - Sound 受信: `Ladyland` が Set する 4 パートステム `sound.{guitar,bass,drums,kbd}` / `.pulse` / `.cue` を
//!   [`FieldResonanceBuffer`] へ流し込み、`sample_resonance(local_now_us)` で読む。
//! - Vision 双方向: [`FieldVisionPlanner`] の差分（`vision.camera` / `vision.light` / `.cue`）を
//!   compact JSON のまま `set_bytes` し、自身の確定 `rev` 以外の外部 `vision.*` 更新は
//!   [`FieldUiNotification::VisionDirective`] としてアプリ側へ通知して追従させる。
//! - 未起動・切断時はエラーを連打せず 5 秒間隔で静かに再試行する。
//!
//! Action: `mem_1CiCXmYmkiPEX9Fz33J2Vw`（SSOT 直行: `mem_1CiBoJfWAz2HpqqSsT4zsL`）
//! Spec: `docs/spec/11-club-field-resonance.md` / Design: `docs/design/11-club-field-resonance.md`

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use club_field::protocol::{FEED, JOIN, JoinReply, JoinRequest, PRESENCE};
use night_core::{
    ClubFieldTarget, ControlSurfaceState, FieldResonanceBuffer, FieldVisionDirective,
    FieldVisionPlanner, ListedFieldEntry, Lpd8Knob, OutboundFeedItem, PRESENCE_LIST_METHOD,
    ResonanceInput, SpaceBlueprint, TimeUs, VISION_CAMERA_SLOT, VISION_LIGHT_SLOT,
    apply_vision_directive, parse_vision_directive, select_preferred_listed_field,
};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::watch;
use unison::ProtocolClient;
use unison::sync::{ConnectedSlave, FEED_PATIENCE, FeedAcceptor, JoinError};

/// 既定の `club-field` エンドポイント（IPv6 loopback）。
pub const DEFAULT_FIELD_ADDR: &str = "[::1]:7879";
pub const ENV_FIELD: &str = "DARK_NIGHT_FIELD";
pub const ENV_FIELD_ADDR: &str = "DARK_NIGHT_FIELD_ADDR";
pub const ENV_FIELD_TARGET: &str = "DARK_NIGHT_FIELD_TARGET";
pub const ENV_FIELD_TOKEN: &str = "DARK_NIGHT_FIELD_TOKEN";
pub const ENV_CLUB_FIELD_JOIN_TOKEN: &str = "CLUB_FIELD_JOIN_TOKEN";

const RECONNECT_RETRY_DELAY: Duration = Duration::from_secs(5);
const PRESENCE_LIST_TIMEOUT: Duration = Duration::from_secs(2);
const OUTBOUND_COALESCE_INTERVAL: Duration = Duration::from_millis(33);
const SHUTDOWN_CLEANUP_TIMEOUT: Duration = Duration::from_millis(300);

// ───────────────────────── 接続設定 ─────────────────────────

#[derive(Clone, PartialEq, Eq)]
pub struct ClubFieldBridgeConfig {
    pub enabled: bool,
    pub addr: SocketAddr,
    /// CLI `--field` または環境変数 `DARK_NIGHT_FIELD_TARGET` で明示固定されたターゲット。
    /// `None` のときは `presence.List` から手元 Field（`~hq` 等）を自動選択し、`List` 未対応時のみ `target` (`~hq`) にフォールバックする。
    pub pinned_target: Option<ClubFieldTarget>,
    /// 明示ターゲット、または自動検出前の初期フォールバック（`~hq`）。
    pub target: ClubFieldTarget,
    /// Chronista Hub が署名した入場券（EdDSA JWT）。ログへの漏洩を防ぐため Debug ではマスクする。
    pub join_token: Option<String>,
}

impl std::fmt::Debug for ClubFieldBridgeConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClubFieldBridgeConfig")
            .field("enabled", &self.enabled)
            .field("addr", &self.addr)
            .field("pinned_target", &self.pinned_target)
            .field("target", &self.target)
            .field("join_token", &self.join_token.as_ref().map(|_| "…"))
            .finish()
    }
}

impl ClubFieldBridgeConfig {
    pub fn is_auto_discover(&self) -> bool {
        self.pinned_target.is_none()
    }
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

fn normalize_optional_token(raw: Option<String>) -> Option<String> {
    raw.and_then(|s| {
        let trimmed = s.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

/// CLI ＞ 環境変数 ＞ 既定 の順で接続設定を解決する純粋関数。
pub fn resolve_field_config(
    cli_target: Option<ClubFieldTarget>,
    cli_addr: Option<SocketAddr>,
    cli_no_field: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> FieldConfigResolution {
    resolve_field_config_with_token(cli_target, cli_addr, None, cli_no_field, env)
}

/// `join_token`（`--field-token` ＞ `DARK_NIGHT_FIELD_TOKEN` ＞ `CLUB_FIELD_JOIN_TOKEN`）も含めて接続設定を解決する純粋関数。
pub fn resolve_field_config_with_token(
    cli_target: Option<ClubFieldTarget>,
    cli_addr: Option<SocketAddr>,
    cli_token: Option<String>,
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

    let pinned_target = match cli_target {
        Some(t) => Some(t),
        None => match env(ENV_FIELD_TARGET) {
            Some(raw) => match ClubFieldTarget::parse(raw.trim()) {
                Ok(parsed) => Some(parsed),
                Err(err) => {
                    warnings.push(format!(
                        "{ENV_FIELD_TARGET}={raw:?} is not a field address ({err}); auto-discovering via presence.List (~hq fallback)"
                    ));
                    None
                }
            },
            None => None,
        },
    };
    let target = pinned_target
        .clone()
        .unwrap_or_else(ClubFieldTarget::default_hq);

    let join_token = normalize_optional_token(cli_token)
        .or_else(|| normalize_optional_token(env(ENV_FIELD_TOKEN)))
        .or_else(|| normalize_optional_token(env(ENV_CLUB_FIELD_JOIN_TOKEN)));

    FieldConfigResolution {
        config: ClubFieldBridgeConfig {
            enabled,
            addr,
            pinned_target,
            target,
            join_token,
        },
        warnings,
    }
}

// ───────────────────────── ハンドル ─────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum FieldUiNotification {
    Connected,
    Disconnected,
    SignalTick,
    VisionDirective(FieldVisionDirective),
}

pub struct FieldBridgeHandle {
    active_target: Arc<Mutex<ClubFieldTarget>>,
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
            active_target: Arc::new(Mutex::new(target)),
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

    /// 接続中の Field に音楽信号（`sound.{guitar,bass,drums,kbd}` / `.pulse` / ライブ `.cue`）があるか。
    pub fn has_musical_signal(&self) -> bool {
        self.shared_buffer
            .lock()
            .ok()
            .is_some_and(|g| g.as_ref().is_some_and(|b| b.has_musical_signal()))
    }

    /// 実際に `Join` 中（または設定中）の Field 正規名（例 `~hq`）。
    pub fn target_canonical(&self) -> String {
        self.active_target
            .lock()
            .map(|g| g.canonical())
            .unwrap_or_else(|_| ClubFieldTarget::default_hq().canonical())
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

/// 5 秒間隔で再試行する `club-field` ブリッジを起動する（ターゲット明示固定）。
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

/// 再試行間隔を指定して起動する（ターゲット明示固定、テスト用）。
pub fn spawn_club_field_bridge_with_retry(
    addr: SocketAddr,
    target: ClubFieldTarget,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
    retry_delay: Duration,
) -> FieldBridgeHandle {
    spawn_club_field_bridge_auto_with_retry(
        addr,
        Some(target),
        blueprint,
        initial_surface,
        boot_instant,
        notify,
        retry_delay,
    )
}

/// `pinned_target == None` のとき `presence.List` から手元 Field（`~hq` 等）を自動選択して入場するブリッジを起動する。
pub fn spawn_club_field_bridge_auto(
    addr: SocketAddr,
    pinned_target: Option<ClubFieldTarget>,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
) -> FieldBridgeHandle {
    spawn_club_field_bridge_auto_with_retry(
        addr,
        pinned_target,
        blueprint,
        initial_surface,
        boot_instant,
        notify,
        RECONNECT_RETRY_DELAY,
    )
}

/// `ClubFieldBridgeConfig`（`join_token` 含む）からブリッジを起動する。
pub fn spawn_club_field_bridge_from_config(
    config: &ClubFieldBridgeConfig,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
) -> FieldBridgeHandle {
    spawn_club_field_bridge_from_config_with_retry(
        config,
        blueprint,
        initial_surface,
        boot_instant,
        notify,
        RECONNECT_RETRY_DELAY,
    )
}

/// `ClubFieldBridgeConfig` と再試行間隔を指定して起動する。
pub fn spawn_club_field_bridge_from_config_with_retry(
    config: &ClubFieldBridgeConfig,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
    retry_delay: Duration,
) -> FieldBridgeHandle {
    spawn_club_field_bridge_full(
        config.addr,
        config.pinned_target.clone(),
        config.join_token.clone(),
        blueprint,
        initial_surface,
        boot_instant,
        notify,
        retry_delay,
    )
}

/// `presence.List` 自動検出（または明示ターゲット固定）と再試行間隔を指定して起動する。
pub fn spawn_club_field_bridge_auto_with_retry(
    addr: SocketAddr,
    pinned_target: Option<ClubFieldTarget>,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
    retry_delay: Duration,
) -> FieldBridgeHandle {
    spawn_club_field_bridge_full(
        addr,
        pinned_target,
        None,
        blueprint,
        initial_surface,
        boot_instant,
        notify,
        retry_delay,
    )
}

#[allow(clippy::too_many_arguments)]
fn spawn_club_field_bridge_full(
    addr: SocketAddr,
    pinned_target: Option<ClubFieldTarget>,
    join_token: Option<String>,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(FieldUiNotification) + Send + Sync + 'static,
    retry_delay: Duration,
) -> FieldBridgeHandle {
    let initial_target = pinned_target
        .clone()
        .unwrap_or_else(ClubFieldTarget::default_hq);
    let active_target = Arc::new(Mutex::new(initial_target));
    let shared_buffer = Arc::new(Mutex::new(None));
    let connected = Arc::new(AtomicBool::new(false));
    let (surface_tx, surface_rx) = watch::channel(initial_surface);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let session = FieldSession {
        addr,
        pinned_target,
        join_token,
        active_target: Arc::clone(&active_target),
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
        active_target,
        shared_buffer,
        connected,
        surface_tx,
        shutdown_tx,
        worker,
    }
}

// ───────────────────────── 単一接続 List + Join ─────────────────────────

#[derive(Deserialize)]
struct WirePresenceListReply {
    fields: Vec<ListedFieldEntry>,
}

async fn connect_and_join_field_slave(
    addr: SocketAddr,
    pinned_target: Option<&ClubFieldTarget>,
    join_token: Option<&str>,
) -> Result<(ClubFieldTarget, ConnectedSlave), JoinError> {
    let client =
        ProtocolClient::insecure_localhost().map_err(|e| JoinError::Network(e.to_string()))?;
    let feed_acceptor = FeedAcceptor::register(&client, FEED).await;

    let entered = async {
        client
            .connect(&addr.to_string())
            .await
            .map_err(|e| JoinError::Network(e.to_string()))?;
        let presence = Arc::new(
            client
                .open_channel(PRESENCE)
                .await
                .map_err(|e| JoinError::Network(e.to_string()))?,
        );

        let resolved = match pinned_target {
            Some(pinned) => pinned.clone(),
            None => {
                let discovered = match tokio::time::timeout(
                    PRESENCE_LIST_TIMEOUT,
                    presence.request::<_, WirePresenceListReply>(PRESENCE_LIST_METHOD, &json!({})),
                )
                .await
                {
                    Ok(Ok(reply)) => select_preferred_listed_field(&reply.fields),
                    _ => None,
                };
                discovered.unwrap_or_else(ClubFieldTarget::default_hq)
            }
        };

        let join_req = JoinRequest {
            owner: resolved.owner.clone(),
            name: resolved.name.clone(),
            join_token: join_token.map(str::to_owned),
        };
        let reply: JoinReply = presence
            .request(JOIN, &join_req)
            .await
            .map_err(|e| JoinError::Network(e.to_string()))?;
        let snapshot = match reply {
            JoinReply::Joined(s) => s,
            JoinReply::Refused { error } => return Err(JoinError::Refused(error)),
        };

        let info = snapshot.info();
        let joined_target = {
            let candidate = if info.owner.is_empty() {
                format!("~{}", info.name)
            } else {
                format!("@{}~{}", info.owner, info.name)
            };
            ClubFieldTarget::parse(&candidate).unwrap_or(resolved)
        };
        let feed_stream = feed_acceptor.wait(FEED_PATIENCE).await?;
        Ok((joined_target, snapshot.into_sync(), presence, feed_stream))
    }
    .await;

    match entered {
        Ok((joined_target, sync_snap, presence, feed_stream)) => {
            let slave = ConnectedSlave::attach(sync_snap, presence, feed_stream, client);
            Ok((joined_target, slave))
        }
        Err(err) => {
            let _ = client.disconnect().await;
            Err(err)
        }
    }
}

// ───────────────────────── セッション ─────────────────────────

struct FieldSession {
    addr: SocketAddr,
    pinned_target: Option<ClubFieldTarget>,
    join_token: Option<String>,
    active_target: Arc<Mutex<ClubFieldTarget>>,
    blueprint: SpaceBlueprint,
    boot_instant: Instant,
    retry_delay: Duration,
    shared_buffer: Arc<Mutex<Option<FieldResonanceBuffer>>>,
    connected: Arc<AtomicBool>,
    notify: Arc<dyn Fn(FieldUiNotification) + Send + Sync>,
}

enum SessionEnd {
    Shutdown,
    Broken,
}

fn has_local_light_override(surface: &ControlSurfaceState) -> bool {
    surface.blackout
        || [
            Lpd8Knob::CeilingIntensity,
            Lpd8Knob::GridDensity,
            Lpd8Knob::AccentMix,
            Lpd8Knob::FloorReflection,
        ]
        .into_iter()
        .any(|k| {
            let ch = &surface.knobs[k as usize];
            ch.overridden || ch.story_value.is_some()
        })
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
                j = connect_and_join_field_slave(
                    self.addr,
                    self.pinned_target.as_ref(),
                    self.join_token.as_deref(),
                ) => j,
                _ = shutdown_rx.changed() => break,
            };
            let (joined_target, mut slave) = match joined {
                Ok(pair) => pair,
                Err(err) => {
                    if !reported_unreachable {
                        reported_unreachable = true;
                        let want = self
                            .pinned_target
                            .as_ref()
                            .map(ClubFieldTarget::canonical)
                            .unwrap_or_else(|| "auto(presence.List)".to_string());
                        eprintln!(
                            "[field] {want} @ {} not reachable ({err}); retrying quietly every {:?}",
                            self.addr, self.retry_delay
                        );
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(self.retry_delay) => continue,
                        _ = shutdown_rx.changed() => break,
                    }
                }
            };
            reported_unreachable = false;
            let joined_canonical = joined_target.canonical();
            if let Ok(mut guard) = self.active_target.lock() {
                *guard = joined_target;
            }
            println!("[field] joined {joined_canonical} @ {}", self.addr);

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
                    eprintln!("[field] left {joined_canonical} (connection lost)");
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
        slave: &mut ConnectedSlave,
        surface_rx: &mut watch::Receiver<ControlSurfaceState>,
        shutdown_rx: &mut watch::Receiver<bool>,
    ) -> SessionEnd {
        let now_us = elapsed_time_us(self.boot_instant);
        let mut buf = FieldResonanceBuffer::new();
        let snapshot = slave.snapshot();

        let mut vision_revs: BTreeMap<String, u64> = BTreeMap::new();
        let mut own_vision_revs: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
        let mut snapshot_directives: Vec<FieldVisionDirective> = Vec::new();

        let mut projected_surface = surface_rx.borrow_and_update().clone();
        for (slot, state) in &snapshot.slots {
            if slot == VISION_CAMERA_SLOT || slot == VISION_LIGHT_SLOT {
                vision_revs.insert(slot.clone(), state.rev);
                let local_overridden = if slot == VISION_CAMERA_SLOT {
                    projected_surface.active_camera_index != 0
                } else {
                    has_local_light_override(&projected_surface)
                };
                if !local_overridden && let Some(dir) = parse_vision_directive(slot, &state.payload)
                {
                    let _ = apply_vision_directive(
                        &mut projected_surface,
                        &self.blueprint,
                        &dir,
                        now_us,
                    );
                    snapshot_directives.push(dir);
                }
            }
        }

        buf.apply_snapshot_slots(
            snapshot
                .slots
                .into_iter()
                .map(|(slot, state)| (slot, state.rev, state.payload.to_vec())),
            now_us,
        );
        let initial_cue_floor = buf.last_cue_seq().unwrap_or(0);
        if let Ok(mut guard) = self.shared_buffer.lock() {
            *guard = Some(buf);
        }

        self.connected.store(true, Ordering::Release);
        (self.notify)(FieldUiNotification::Connected);

        let mut planner = FieldVisionPlanner::with_cue_baseline(
            projected_surface.emitted_cue_count,
            initial_cue_floor,
        );
        if !snapshot_directives.is_empty() {
            // Snapshot から実際に引き継いだ slot のみを個別に吸収し、再 Set を抑止しつつ
            // ローカル override 側や未設定側の slot は直後の init_items で確実に Set する
            for dir in &snapshot_directives {
                planner.absorb_applied_directive(&self.blueprint, &projected_surface, dir);
            }
            for dir in snapshot_directives {
                (self.notify)(FieldUiNotification::VisionDirective(dir));
            }
        }

        let init_items = planner.diff(&self.blueprint, &projected_surface);
        if !send_outbound_items(slave, init_items, &mut own_vision_revs, shutdown_rx).await {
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
                    let mut sound_applied = false;
                    let mut observed_seq: Option<u64> = None;
                    let mut pending_vision: Vec<FieldVisionDirective> = Vec::new();

                    for u in &updates {
                        if u.slot == VISION_CAMERA_SLOT || u.slot == VISION_LIGHT_SLOT {
                            if vision_revs.get(&u.slot).is_some_and(|&cur| u.rev <= cur) {
                                continue;
                            }
                            vision_revs.insert(u.slot.clone(), u.rev);
                            let is_own = own_vision_revs
                                .get_mut(&u.slot)
                                .is_some_and(|set| {
                                    let hit = set.remove(&u.rev);
                                    set.retain(|&r| r > u.rev);
                                    hit
                                });
                            if is_own {
                                continue;
                            }
                            if let Some(dir) = parse_vision_directive(&u.slot, u.as_bytes()) {
                                pending_vision.push(dir);
                            }
                        } else if let Ok(mut guard) = self.shared_buffer.lock()
                            && let Some(buf) = guard.as_mut()
                        {
                            sound_applied |= buf.apply_slot_update(&u.slot, u.rev, u.as_bytes(), now_us);
                            observed_seq = buf.last_cue_seq();
                        }
                    }

                    if let Some(seq) = observed_seq {
                        planner.observe_cue_seq(seq);
                    }
                    if !pending_vision.is_empty() {
                        let mut projected = surface_rx.borrow().clone();
                        for dir in &pending_vision {
                            let _ = apply_vision_directive(
                                &mut projected,
                                &self.blueprint,
                                dir,
                                now_us,
                            );
                            planner.absorb_applied_directive(&self.blueprint, &projected, dir);
                        }
                        for dir in pending_vision {
                            (self.notify)(FieldUiNotification::VisionDirective(dir));
                        }
                    }
                    if sound_applied {
                        (self.notify)(FieldUiNotification::SignalTick);
                    }
                }
                Ok(()) = surface_rx.changed() => {
                    let latest = surface_rx.borrow_and_update().clone();
                    if let Ok(guard) = self.shared_buffer.lock()
                        && let Some(buf) = guard.as_ref()
                        && let Some(seq) = buf.last_cue_seq()
                    {
                        planner.observe_cue_seq(seq);
                    }
                    let items = planner.diff(&self.blueprint, &latest);
                    if !send_outbound_items(slave, items, &mut own_vision_revs, shutdown_rx).await {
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

/// 差分を compact JSON で `set_bytes` し、確定した `vision.*` の `rev` を `own_vision_revs` に記録する。
async fn send_outbound_items(
    slave: &ConnectedSlave,
    items: Vec<OutboundFeedItem>,
    own_vision_revs: &mut BTreeMap<String, BTreeSet<u64>>,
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
            Some(Ok(confirmed)) => {
                if item.slot == VISION_CAMERA_SLOT || item.slot == VISION_LIGHT_SLOT {
                    own_vision_revs
                        .entry(item.slot)
                        .or_default()
                        .insert(confirmed.rev);
                }
            }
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
