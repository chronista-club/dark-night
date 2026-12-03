//! `floor-burst` (`club.chronista.floor_burst`) 双方向 QUIC 共鳴ブリッジ（スピーカー無音 `TimeUs` 同期 + `FeedState` 送出）。
//! Action: `mem_1CheU7x8uXqDQ31RkyHHeg`

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use night_core::{
    BurstSlotUpdate, BurstSlotValue, BurstTimeline, ControlSurfaceState, OutboundFeedItem,
    OutboundSurfaceTracker, ResonanceInput, SpaceBlueprint, TimeUs, TimedResonanceBuffer,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;
use unison::network::stream::TypedFrame;
use unison::network::{ProtocolClient, UnisonChannel, UnisonStream};
use unison::sync::{FEED_PATIENCE, FeedAcceptor};

pub const PROTOCOL_NAME: &str = "floor-burst";
pub const NAMESPACE: &str = "club.chronista.floor_burst";
pub const CONTROL_CHANNEL: &str = "burst.control";
pub const STATE_FEED_CHANNEL: &str = "burst.state.feed";
pub const AUDIO_FEED_CHANNEL: &str = "burst.audio.feed";
pub const METHOD_JOIN: &str = "Join";
pub const METHOD_FEED_STATE: &str = "FeedState";
pub const DARK_NIGHT_DIVER_NAME: &str = "DarkNight";

const RECONNECT_RETRY_DELAY: Duration = Duration::from_secs(2);
const OUTBOUND_COALESCE_INTERVAL: Duration = Duration::from_millis(33);
const SHUTDOWN_CLEANUP_TIMEOUT: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BurstUiNotification {
    Connected,
    Disconnected,
    SignalTick,
}

#[derive(Serialize)]
struct WireJoinRequest {
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct WireJoinReply {
    timeline: BurstTimeline,
    #[serde(default)]
    slots: BTreeMap<String, BurstSlotValue>,
    #[serde(default)]
    history: Vec<BurstSlotUpdate>,
}

#[derive(Serialize)]
struct WireFeedStateRequest {
    slot: String,
    at_time_us: TimeUs,
    value: Value,
}

pub struct BurstBridgeHandle {
    shared_buffer: Arc<Mutex<Option<TimedResonanceBuffer>>>,
    connected: Arc<AtomicBool>,
    surface_tx: watch::Sender<ControlSurfaceState>,
    shutdown_tx: watch::Sender<bool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl BurstBridgeHandle {
    /// Disabled (standalone `--no-burst`) handle with zero background threads.
    pub fn disabled(initial_surface: ControlSurfaceState) -> Self {
        let (surface_tx, _) = watch::channel(initial_surface);
        let (shutdown_tx, _) = watch::channel(false);
        Self {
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

    pub fn publish_surface(&self, surface: &ControlSurfaceState) {
        self.surface_tx.send_replace(surface.clone());
    }

    /// Returns the active `floor-burst` playhead `TimeUs` when connected, or `local_now_us` when standalone,
    /// so pad timestamps (`Flash` / `ReleaseOverrides`) always match `sample_resonance`'s clock domain.
    pub fn playhead_at(&self, local_now_us: TimeUs) -> TimeUs {
        if let Ok(guard) = self.shared_buffer.lock()
            && let Some(buf) = guard.as_ref()
        {
            return buf.playhead_at(local_now_us);
        }
        local_now_us
    }

    pub fn sample_resonance(&self, local_now_us: TimeUs) -> ResonanceInput {
        if let Ok(mut guard) = self.shared_buffer.lock()
            && let Some(buf) = guard.as_mut()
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

impl Drop for BurstBridgeHandle {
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

pub fn spawn_floor_burst_bridge(
    addr: SocketAddr,
    blueprint: SpaceBlueprint,
    initial_surface: ControlSurfaceState,
    boot_instant: Instant,
    notify: impl Fn(BurstUiNotification) + Send + Sync + 'static,
) -> BurstBridgeHandle {
    let shared_buffer = Arc::new(Mutex::new(None));
    let connected = Arc::new(AtomicBool::new(false));
    let (surface_tx, surface_rx) = watch::channel(initial_surface);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let notify = Arc::new(notify);

    let buf_worker = Arc::clone(&shared_buffer);
    let conn_worker = Arc::clone(&connected);

    let worker = std::thread::Builder::new()
        .name("dark-night-burst".to_string())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(run_burst_loop(
                addr,
                blueprint,
                boot_instant,
                buf_worker,
                conn_worker,
                surface_rx,
                shutdown_rx,
                notify,
            ));
        })
        .ok();

    BurstBridgeHandle {
        shared_buffer,
        connected,
        surface_tx,
        shutdown_tx,
        worker,
    }
}

async fn connect_session(
    addr: SocketAddr,
    boot_instant: Instant,
    shared_buffer: &Arc<Mutex<Option<TimedResonanceBuffer>>>,
) -> Option<(ProtocolClient, UnisonChannel, UnisonStream, UnisonStream)> {
    let client = ProtocolClient::insecure_localhost().ok()?;
    // Register FeedAcceptors BEFORE connecting/sending Join so server-initiated streams are never missed.
    let state_acceptor = FeedAcceptor::register(&client, STATE_FEED_CHANNEL).await;
    let audio_acceptor = FeedAcceptor::register(&client, AUDIO_FEED_CHANNEL).await;

    client.connect(&addr.to_string()).await.ok()?;
    let control = match client.open_channel(CONTROL_CHANNEL).await {
        Ok(ch) => ch,
        Err(_) => {
            let _ = client.disconnect().await;
            return None;
        }
    };

    let join_req = WireJoinRequest {
        display_name: Some(DARK_NIGHT_DIVER_NAME.to_string()),
    };
    let reply: WireJoinReply = match control.request(METHOD_JOIN, &join_req).await {
        Ok(r) => r,
        Err(_) => {
            let _ = control.close().await;
            let _ = client.disconnect().await;
            return None;
        }
    };

    let Ok(state_stream) = state_acceptor.wait(FEED_PATIENCE).await else {
        let _ = control.close().await;
        let _ = client.disconnect().await;
        return None;
    };
    let Ok(audio_stream) = audio_acceptor.wait(FEED_PATIENCE).await else {
        let _ = state_stream.close_stream().await;
        let _ = control.close().await;
        let _ = client.disconnect().await;
        return None;
    };

    let now_us = elapsed_time_us(boot_instant);
    let mut res_buf = TimedResonanceBuffer::new(reply.timeline, now_us);
    res_buf.apply_snapshot(reply.slots, reply.history, now_us);
    if let Ok(mut guard) = shared_buffer.lock() {
        *guard = Some(res_buf);
    }

    Some((client, control, state_stream, audio_stream))
}

async fn send_outbound_items(
    control: &UnisonChannel,
    items: Vec<OutboundFeedItem>,
    at_time_us: TimeUs,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> bool {
    let mut had_coalesced = false;
    for item in items {
        if *shutdown_rx.borrow() {
            return false;
        }
        if !item.immediate {
            had_coalesced = true;
        }
        let req = WireFeedStateRequest {
            slot: item.slot,
            at_time_us,
            value: item.value,
        };
        let res = tokio::select! {
            r = control.request::<_, Value>(METHOD_FEED_STATE, &req) => Some(r),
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

async fn shutdown_session(
    client: ProtocolClient,
    control: UnisonChannel,
    state_stream: UnisonStream,
    audio_stream: UnisonStream,
) {
    let _ = tokio::time::timeout(SHUTDOWN_CLEANUP_TIMEOUT, async {
        let _ = state_stream.close_stream().await;
        let _ = audio_stream.close_stream().await;
        let _ = control.close().await;
        let _ = client.disconnect().await;
    })
    .await;
}

#[allow(clippy::too_many_arguments)]
async fn run_burst_loop(
    addr: SocketAddr,
    blueprint: SpaceBlueprint,
    boot_instant: Instant,
    shared_buffer: Arc<Mutex<Option<TimedResonanceBuffer>>>,
    connected: Arc<AtomicBool>,
    mut surface_rx: watch::Receiver<ControlSurfaceState>,
    mut shutdown_rx: watch::Receiver<bool>,
    notify: Arc<dyn Fn(BurstUiNotification) + Send + Sync>,
) {
    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        let session_opt = tokio::select! {
            s = connect_session(addr, boot_instant, &shared_buffer) => s,
            _ = shutdown_rx.changed() => break,
        };

        let Some((client, control, state_stream, audio_stream)) = session_opt else {
            tokio::select! {
                _ = tokio::time::sleep(RECONNECT_RETRY_DELAY) => continue,
                _ = shutdown_rx.changed() => break,
            }
        };

        connected.store(true, Ordering::Release);
        notify(BurstUiNotification::Connected);

        let mut tracker = {
            let initial_surface = surface_rx.borrow_and_update().clone();
            let mut t =
                OutboundSurfaceTracker::with_cue_baseline(initial_surface.emitted_cue_count);
            let now_us = elapsed_time_us(boot_instant);
            let playhead = shared_buffer
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|b| b.playhead_at(now_us)))
                .unwrap_or(now_us);
            let init_items = t.diff(&blueprint, &initial_surface);
            if !init_items.is_empty()
                && !send_outbound_items(&control, init_items, playhead, &mut shutdown_rx).await
            {
                connected.store(false, Ordering::Release);
                if let Ok(mut guard) = shared_buffer.lock() {
                    *guard = None;
                }
                notify(BurstUiNotification::Disconnected);
                shutdown_session(client, control, state_stream, audio_stream).await;
                if *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            t
        };

        let mut session_broken = false;
        while !session_broken {
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    break;
                }
                state_frame = state_stream.recv_typed_frame() => {
                    match state_frame {
                        Ok(TypedFrame::Raw(bytes)) => {
                            if let Ok(update) = serde_json::from_slice::<BurstSlotUpdate>(&bytes) {
                                let now_us = elapsed_time_us(boot_instant);
                                if let Ok(mut guard) = shared_buffer.lock()
                                    && let Some(buf) = guard.as_mut()
                                {
                                    buf.schedule_update(update, now_us);
                                }
                                notify(BurstUiNotification::SignalTick);
                            }
                        }
                        Ok(TypedFrame::Protocol(_)) => {}
                        Err(_) => {
                            session_broken = true;
                        }
                    }
                }
                audio_frame = audio_stream.recv_typed_frame() => {
                    match audio_frame {
                        Ok(TypedFrame::Raw(bytes)) => {
                            let now_us = elapsed_time_us(boot_instant);
                            if let Ok(mut guard) = shared_buffer.lock()
                                && let Some(buf) = guard.as_mut()
                            {
                                buf.ingest_audio_chunk(&bytes, now_us);
                            }
                        }
                        Ok(TypedFrame::Protocol(_)) => {}
                        Err(_) => {
                            session_broken = true;
                        }
                    }
                }
                Ok(()) = surface_rx.changed() => {
                    let latest = surface_rx.borrow_and_update().clone();
                    let items = tracker.diff(&blueprint, &latest);
                    if !items.is_empty() {
                        let now_us = elapsed_time_us(boot_instant);
                        let playhead = shared_buffer
                            .lock()
                            .ok()
                            .and_then(|g| g.as_ref().map(|b| b.playhead_at(now_us)))
                            .unwrap_or(now_us);
                        if !send_outbound_items(&control, items, playhead, &mut shutdown_rx).await {
                            session_broken = true;
                        }
                    }
                }
            }
        }

        connected.store(false, Ordering::Release);
        if let Ok(mut guard) = shared_buffer.lock() {
            *guard = None;
        }
        if !*shutdown_rx.borrow() {
            notify(BurstUiNotification::Disconnected);
        }
        shutdown_session(client, control, state_stream, audio_stream).await;
        if *shutdown_rx.borrow() {
            break;
        }
    }
}
