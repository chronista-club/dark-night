//! `lnx` 専用ブリッジ層 — `Lnx/dark-night/<lease_token>/...` のみを入出力し、物理 CoreMIDI 直読みを行わない。
//! Action: `mem_1CheEjktMSxYknKkXdCde6`, `mem_1ChjKXzbsZ1NnAaL8aZgZd`

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lnx_client::Client;
use lnx_client::protocol::{
    PROTOCOL_VERSION, Phase,
    wire::{Event, Hello, Quiesced, SendMidi, SetEnabled, Snapshot},
};
use night_core::{Lpd8InputEvent, Rgb8, encode_lpd8_led_sysex, encode_lpd8_program_get};
use tokio::sync::watch;

pub const DARK_NIGHT_CLIENT_ID: &str = "dark-night";
pub const DARK_NIGHT_DISPLAY_NAME: &str = "DarkNight";
pub const LPD8_GEAR_ID: &str = "lpd8";
pub const LNX_APP_GROUP_ID: &str = "3EQKG4B352.tech.anycreative.lnx";
pub const LNX_APP_SUPPORT_REL: &str =
    "Library/Application Support/tech.anycreative.lnx-server/endpoint.json";

/// Returns candidate `endpoint.json` paths in priority order:
/// 1) Explicit `LNX_ENDPOINT_PATH` override
/// 2) Shared macOS App Group container (`3EQKG4B352.tech.anycreative.lnx/endpoint.json`),
///    unwrapping App Sandbox `$HOME` (`.../Library/Containers/<bundle-id>/Data`) when present
/// 3) Standard `$HOME/Library/Application Support/tech.anycreative.lnx-server/endpoint.json`
pub fn resolve_lnx_endpoint_candidates(
    env_override: Option<&Path>,
    home_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(3);
    if let Some(custom) = env_override
        && !custom.as_os_str().is_empty()
    {
        out.push(custom.to_path_buf());
    }
    if let Some(home) = home_dir {
        let library_dir = sandbox_host_library_dir(home).unwrap_or_else(|| home.join("Library"));
        let group_dir = library_dir.join("Group Containers").join(LNX_APP_GROUP_ID);
        out.push(group_dir.join("endpoint.json"));
        out.push(group_dir.join("server/endpoint.json"));
        out.push(home.join(LNX_APP_SUPPORT_REL));
    }
    out
}

fn sandbox_host_library_dir(home: &Path) -> Option<PathBuf> {
    if home.file_name() != Some(OsStr::new("Data")) {
        return None;
    }
    let container_dir = home.parent()?;
    let containers_root = container_dir.parent()?;
    if containers_root.file_name() != Some(OsStr::new("Containers")) {
        return None;
    }
    let library_dir = containers_root.parent()?;
    if library_dir.file_name() != Some(OsStr::new("Library")) {
        return None;
    }
    Some(library_dir.to_path_buf())
}

pub async fn connect_lnx_from_paths(
    candidates: &[PathBuf],
    hello: Hello,
) -> anyhow::Result<(Client, Snapshot)> {
    let mut last_err = None;
    for path in candidates {
        match Client::load_endpoint(path) {
            Ok(endpoint) => match Client::connect(&endpoint, hello.clone()).await {
                Ok(conn) => return Ok(conn),
                Err(err) => last_err = Some(err),
            },
            Err(err) => last_err = Some(err),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("no lnx endpoint.json candidate found")))
}

async fn connect_lnx_with_candidates(hello: Hello) -> anyhow::Result<(Client, Snapshot)> {
    let env_override = std::env::var_os("LNX_ENDPOINT_PATH").map(PathBuf::from);
    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    let candidates = resolve_lnx_endpoint_candidates(env_override.as_deref(), home_dir.as_deref());
    connect_lnx_from_paths(&candidates, hello).await
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lpd8SessionDirective {
    /// Gear absent or owned by another app (`ladyland` / `vp`): wait quietly without stealing.
    Idle,
    /// `lpd8` is physically present and unassigned: politely request assignment (`takeover = false`).
    RequestEnable { expected_revision: u64 },
    /// Active lease belongs to our session: attach authorized `Lnx/dark-night/<token>/...` ports.
    ActiveLease {
        lease_token: String,
        authorized_inputs: Vec<String>,
        authorized_output: Option<String>,
    },
    /// Lease is releasing: detach CoreMIDI bridge immediately and send `Quiesced`.
    Quiesce { lease_token: String },
}

pub fn is_authorized_lnx_port(port_name: &str, client_id: &str, lease_token: &str) -> bool {
    if client_id.is_empty() || lease_token.is_empty() {
        return false;
    }
    let required_prefix = format!("Lnx/{client_id}/{lease_token}/");
    port_name.starts_with(&required_prefix)
}

pub fn plan_lpd8_directive(
    snapshot: &Snapshot,
    already_requested_auto_enable: bool,
) -> Lpd8SessionDirective {
    let Some(gear) = snapshot
        .gears
        .iter()
        .find(|g| g.state.gear_id == LPD8_GEAR_ID || g.state.profile_id == LPD8_GEAR_ID)
    else {
        return Lpd8SessionDirective::Idle;
    };

    if let Some(lease) = &gear.state.lease
        && lease.session_id == snapshot.session_id
    {
        if gear.state.phase == Phase::Active {
            let authorized_inputs = gear
                .native_ports
                .inputs
                .iter()
                .filter(|name| is_authorized_lnx_port(name, DARK_NIGHT_CLIENT_ID, &lease.token))
                .cloned()
                .collect();
            let authorized_output = gear
                .native_ports
                .outputs
                .iter()
                .find(|name| is_authorized_lnx_port(name, DARK_NIGHT_CLIENT_ID, &lease.token))
                .cloned();
            return Lpd8SessionDirective::ActiveLease {
                lease_token: lease.token.clone(),
                authorized_inputs,
                authorized_output,
            };
        }
        return Lpd8SessionDirective::Quiesce {
            lease_token: lease.token.clone(),
        };
    }

    if gear.state.present
        && gear.state.assignment.client_id.is_none()
        && gear.state.phase == Phase::Off
        && !already_requested_auto_enable
    {
        return Lpd8SessionDirective::RequestEnable {
            expected_revision: gear.state.assignment.revision,
        };
    }

    Lpd8SessionDirective::Idle
}

#[derive(Clone, Debug)]
pub enum BridgeUiNotification {
    Connected,
    Disconnected,
    Input(Lpd8InputEvent),
}

pub struct LnxBridgeHandle {
    led_tx: watch::Sender<[Rgb8; 8]>,
    shutdown_tx: watch::Sender<bool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl LnxBridgeHandle {
    pub fn set_pad_colors(&self, colors: [Rgb8; 8]) {
        self.led_tx.send_if_modified(|current| {
            if *current != colors {
                *current = colors;
                true
            } else {
                false
            }
        });
    }
}

impl Drop for LnxBridgeHandle {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_midi {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use night_core::{Lpd8InputEvent, Lpd8MidiMapper};

    use super::{DARK_NIGHT_CLIENT_ID, is_authorized_lnx_port};

    pub struct ActiveVirtualBridge {
        pub lease_token: String,
        pub output_port_name: Option<String>,
        _client: coremidi::Client,
        _inputs: Vec<coremidi::InputPort>,
    }

    impl ActiveVirtualBridge {
        pub async fn attach(
            lease_token: String,
            authorized_inputs: &[String],
            output_port_name: Option<String>,
            mapper: Arc<Mutex<Lpd8MidiMapper>>,
            notify: Arc<dyn Fn(Lpd8InputEvent) + Send + Sync>,
            shutdown_rx: &mut tokio::sync::watch::Receiver<bool>,
        ) -> Option<Self> {
            let client = coremidi::Client::new("DarkNight lnx bridge").ok()?;
            let mut inputs = Vec::new();

            // Retry briefly in case CoreMIDI virtual source registration lags behind QUIC snapshot by a few ms
            for attempt in 0..10 {
                if authorized_inputs.is_empty() {
                    break;
                }
                for source in coremidi::Sources {
                    let Some(display_name) = source.display_name() else {
                        continue;
                    };
                    if !is_authorized_lnx_port(&display_name, DARK_NIGHT_CLIENT_ID, &lease_token)
                        || !authorized_inputs.contains(&display_name)
                    {
                        continue;
                    }
                    let mapper_ref = Arc::clone(&mapper);
                    let notify_ref = Arc::clone(&notify);
                    if let Ok(in_port) = client.input_port("DarkNight lnx in", move |packet_list| {
                        let mut decoded = Vec::new();
                        if let Ok(mut m) = mapper_ref.lock() {
                            for packet in packet_list.iter() {
                                decoded.extend(m.decode_packet(packet.data()));
                            }
                        }
                        for ev in decoded {
                            notify_ref(ev);
                        }
                    }) && in_port.connect_source(&source).is_ok()
                    {
                        inputs.push(in_port);
                    }
                }
                if !inputs.is_empty() {
                    break;
                }
                if attempt < 9 {
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_millis(35)) => {}
                        _ = shutdown_rx.changed() => return None,
                    }
                }
            }

            if !authorized_inputs.is_empty() && inputs.is_empty() {
                return None;
            }

            Some(Self {
                lease_token,
                output_port_name,
                _client: client,
                _inputs: inputs,
            })
        }
    }
}

pub fn spawn_lnx_lpd8_bridge(
    initial_leds: [Rgb8; 8],
    notify: impl Fn(BridgeUiNotification) + Send + Sync + 'static,
) -> LnxBridgeHandle {
    let (led_tx, led_rx) = watch::channel(initial_leds);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let notify = Arc::new(notify);

    let worker = std::thread::Builder::new()
        .name("dark-night-lnx".to_string())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(run_bridge_loop(led_rx, shutdown_rx, notify));
        })
        .ok();

    LnxBridgeHandle {
        led_tx,
        shutdown_tx,
        worker,
    }
}

const INITIAL_SYSEX_PACING: Duration = Duration::from_millis(55);
const SHUTDOWN_CLEANUP_TIMEOUT: Duration = Duration::from_millis(300);

/// Build the initial SysEx sequence upon `ActiveLease` attach:
/// 1) Immediate 56-byte RGB LED projection so pads light up right away,
/// 2) Program 1..=4 GET requests (9 bytes each), all paced by `INITIAL_SYSEX_PACING`
///    so LPD8 mk2 (~100ms SysEx service budget) never drops a frame.
pub fn build_initial_lease_sysex_burst(initial_colors: &[Rgb8; 8]) -> Vec<(Vec<u8>, Duration)> {
    let mut seq = Vec::with_capacity(5);
    seq.push((
        encode_lpd8_led_sysex(initial_colors).to_vec(),
        INITIAL_SYSEX_PACING,
    ));
    for prog in 1..=4 {
        if let Some(req) = encode_lpd8_program_get(prog) {
            seq.push((req.to_vec(), INITIAL_SYSEX_PACING));
        }
    }
    seq
}

async fn push_led_frame(client: &Client, lease_token: &str, out_port: &str, colors: &[Rgb8; 8]) {
    if !is_authorized_lnx_port(out_port, DARK_NIGHT_CLIENT_ID, lease_token) {
        return;
    }
    let sysex = encode_lpd8_led_sysex(colors);
    let _ = client
        .send_midi(&SendMidi {
            gear_id: LPD8_GEAR_ID.to_string(),
            lease_token: lease_token.to_string(),
            port_name: out_port.to_string(),
            bytes: sysex.to_vec(),
        })
        .await;
}

async fn sync_initial_lease_output(
    client: &Client,
    lease_token: &str,
    out_port: &str,
    initial_colors: &[Rgb8; 8],
    shutdown_rx: &mut watch::Receiver<bool>,
) {
    if !is_authorized_lnx_port(out_port, DARK_NIGHT_CLIENT_ID, lease_token) {
        return;
    }
    for (bytes, delay_after) in build_initial_lease_sysex_burst(initial_colors) {
        if *shutdown_rx.borrow() {
            return;
        }
        let msg = SendMidi {
            gear_id: LPD8_GEAR_ID.to_string(),
            lease_token: lease_token.to_string(),
            port_name: out_port.to_string(),
            bytes,
        };
        tokio::select! {
            _ = client.send_midi(&msg) => {}
            _ = shutdown_rx.changed() => return,
        }
        tokio::select! {
            _ = tokio::time::sleep(delay_after) => {}
            _ = shutdown_rx.changed() => return,
        }
    }
}

async fn shutdown_cleanup(client: Client, active_out: Option<(String, String)>) {
    let _ = tokio::time::timeout(SHUTDOWN_CLEANUP_TIMEOUT, async {
        if let Some((tok, out_port)) = active_out {
            push_led_frame(&client, &tok, &out_port, &[Rgb8::OFF; 8]).await;
        }
        let _ = client.close().await;
    })
    .await;
}

async fn run_bridge_loop(
    mut led_rx: watch::Receiver<[Rgb8; 8]>,
    mut shutdown_rx: watch::Receiver<bool>,
    notify: Arc<dyn Fn(BridgeUiNotification) + Send + Sync>,
) {
    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        let hello = Hello {
            protocol_version: PROTOCOL_VERSION,
            client_id: DARK_NIGHT_CLIENT_ID.to_string(),
            display_name: DARK_NIGHT_DISPLAY_NAME.to_string(),
            auth_token: String::new(),
            native_midi: true,
            initial_enabled_profiles: vec![],
        };

        let connect_outcome = tokio::select! {
            res = connect_lnx_with_candidates(hello) => res,
            _ = shutdown_rx.changed() => break,
        };
        let Ok((client, mut snapshot)) = connect_outcome else {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(2)) => continue,
                _ = shutdown_rx.changed() => break,
            }
        };

        let mut requested_auto_enable = false;
        let mut last_sent_leds: Option<[Rgb8; 8]> = None;
        #[cfg(target_os = "macos")]
        let mapper = Arc::new(std::sync::Mutex::new(night_core::Lpd8MidiMapper::new()));
        #[cfg(target_os = "macos")]
        let mut active_bridge: Option<macos_midi::ActiveVirtualBridge> = None;
        #[cfg(not(target_os = "macos"))]
        let mut active_lease_info: Option<(String, Option<String>)> = None;

        loop {
            if *shutdown_rx.borrow() {
                #[cfg(target_os = "macos")]
                let active_out = active_bridge
                    .take()
                    .and_then(|b| b.output_port_name.map(|p| (b.lease_token, p)));
                #[cfg(not(target_os = "macos"))]
                let active_out = active_lease_info
                    .take()
                    .and_then(|(tok, out)| out.map(|p| (tok, p)));
                shutdown_cleanup(client, active_out).await;
                return;
            }

            let directive = plan_lpd8_directive(&snapshot, requested_auto_enable);
            match directive {
                Lpd8SessionDirective::RequestEnable { expected_revision } => {
                    requested_auto_enable = true;
                    let enable_req = SetEnabled {
                        gear_id: LPD8_GEAR_ID.to_string(),
                        enabled: true,
                        expected_revision,
                        takeover: false,
                    };
                    let outcome = tokio::select! {
                        res = client.set_enabled(&enable_req) => Some(res),
                        _ = shutdown_rx.changed() => None,
                    };
                    if let Some(Ok(next_snap)) = outcome {
                        snapshot = next_snap;
                        continue;
                    }
                }
                Lpd8SessionDirective::ActiveLease {
                    lease_token,
                    authorized_inputs,
                    authorized_output,
                } => {
                    let mut newly_connected = false;
                    #[cfg(target_os = "macos")]
                    {
                        let needs_attach = active_bridge
                            .as_ref()
                            .is_none_or(|b| b.lease_token != lease_token);
                        if needs_attach {
                            drop(active_bridge.take());
                            let notify_in = Arc::clone(&notify);
                            active_bridge = macos_midi::ActiveVirtualBridge::attach(
                                lease_token.clone(),
                                &authorized_inputs,
                                authorized_output.clone(),
                                Arc::clone(&mapper),
                                Arc::new(move |ev| notify_in(BridgeUiNotification::Input(ev))),
                                &mut shutdown_rx,
                            )
                            .await;
                            newly_connected = active_bridge.is_some();
                        }
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = authorized_inputs;
                        if active_lease_info
                            .as_ref()
                            .is_none_or(|(tok, _)| tok != &lease_token)
                        {
                            active_lease_info =
                                Some((lease_token.clone(), authorized_output.clone()));
                            newly_connected = true;
                        }
                    }

                    if newly_connected {
                        notify(BridgeUiNotification::Connected);
                        if let Some(out_port) = authorized_output.as_deref() {
                            let desired = *led_rx.borrow_and_update();
                            sync_initial_lease_output(
                                &client,
                                &lease_token,
                                out_port,
                                &desired,
                                &mut shutdown_rx,
                            )
                            .await;
                            last_sent_leds = Some(desired);
                        }
                    }
                }
                Lpd8SessionDirective::Quiesce { lease_token } => {
                    #[cfg(target_os = "macos")]
                    let was_connected = active_bridge.take().is_some();
                    #[cfg(not(target_os = "macos"))]
                    let was_connected = active_lease_info.take().is_some();

                    last_sent_leds = None;
                    if was_connected {
                        notify(BridgeUiNotification::Disconnected);
                    }
                    let _ = client
                        .quiesced(&Quiesced {
                            gear_id: LPD8_GEAR_ID.to_string(),
                            lease_token,
                        })
                        .await;
                }
                Lpd8SessionDirective::Idle => {
                    #[cfg(target_os = "macos")]
                    let was_connected = active_bridge.take().is_some();
                    #[cfg(not(target_os = "macos"))]
                    let was_connected = active_lease_info.take().is_some();

                    last_sent_leds = None;
                    if was_connected {
                        notify(BridgeUiNotification::Disconnected);
                    }
                }
            }

            tokio::select! {
                _ = shutdown_rx.changed() => {
                    #[cfg(target_os = "macos")]
                    let active_out = active_bridge
                        .take()
                        .and_then(|b| b.output_port_name.map(|p| (b.lease_token, p)));
                    #[cfg(not(target_os = "macos"))]
                    let active_out = active_lease_info
                        .take()
                        .and_then(|(tok, out)| out.map(|p| (tok, p)));
                    shutdown_cleanup(client, active_out).await;
                    return;
                }
                Ok(()) = led_rx.changed() => {
                    let desired = *led_rx.borrow_and_update();
                    if last_sent_leds != Some(desired) {
                        #[cfg(target_os = "macos")]
                        if let Some(b) = active_bridge.as_ref()
                            && let Some(out_port) = b.output_port_name.as_deref()
                        {
                            push_led_frame(&client, &b.lease_token, out_port, &desired).await;
                            last_sent_leds = Some(desired);
                            tokio::time::sleep(Duration::from_millis(35)).await;
                        }
                        #[cfg(not(target_os = "macos"))]
                        if let Some((tok, Some(out_port))) = active_lease_info.as_ref() {
                            push_led_frame(&client, tok, out_port, &desired).await;
                            last_sent_leds = Some(desired);
                        }
                    }
                }
                ev = client.recv_event() => {
                    match ev {
                        Ok(Event::State { snapshot: next }) => {
                            snapshot = next;
                        }
                        Ok(Event::Quiesce { gear_id, lease_token, .. }) if gear_id == LPD8_GEAR_ID => {
                            #[cfg(target_os = "macos")]
                            let was_connected = active_bridge.take().is_some();
                            #[cfg(not(target_os = "macos"))]
                            let was_connected = active_lease_info.take().is_some();

                            last_sent_leds = None;
                            if was_connected {
                                notify(BridgeUiNotification::Disconnected);
                            }
                            let _ = client.quiesced(&Quiesced { gear_id, lease_token }).await;
                            if let Ok(fresh) = client.snapshot().await {
                                snapshot = fresh;
                            }
                        }
                        Ok(_) => {}
                        Err(_) => {
                            #[cfg(target_os = "macos")]
                            let was_connected = active_bridge.take().is_some();
                            #[cfg(not(target_os = "macos"))]
                            let was_connected = active_lease_info.take().is_some();
                            if was_connected {
                                notify(BridgeUiNotification::Disconnected);
                            }
                            break;
                        }
                    }
                }
            }
        }
    }
}
