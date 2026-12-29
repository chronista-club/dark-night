use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use dark_night::bundle_paths::{RuntimePathOverrides, RuntimePaths, resolve_runtime_paths};
use dark_night::inspect_bunker_path;
use night_core::{ControlSurfaceState, Lpd8Knob, Lpd8Pad, TimeUs};

#[derive(Debug, Parser)]
#[command(
    name = "dark-night",
    version,
    about = "DarkNight — Spatial Performance Instrument"
)]
struct Cli {
    /// Path to .club KDL blueprint file (defaults to clubs/bunker.kdl or bundled resource)
    #[arg(long)]
    club: Option<PathBuf>,

    /// Directory containing Khronos Slang / Metal shaders (defaults to shaders or bundled resource)
    #[arg(long)]
    shaders_dir: Option<PathBuf>,

    /// Validate blueprint and render graph only (headless check)
    #[arg(long)]
    check: bool,

    /// Render a single frame on Metal GPU to PNG and exit
    #[arg(long)]
    dump_frame: Option<PathBuf>,

    /// Frame width for window or --dump-frame
    #[arg(long, default_value_t = 1440)]
    width: u32,

    /// Frame height for window or --dump-frame
    #[arg(long, default_value_t = 900)]
    height: u32,

    /// Initial camera slot (1..=4)
    #[arg(long, default_value_t = 1)]
    camera: u8,

    /// Optional K1 main grid intensity override (0.0..=1.0)
    #[arg(long)]
    main_intensity: Option<f64>,

    /// Optional K2 grid density override (0.0..=1.0)
    #[arg(long)]
    grid_density: Option<f64>,

    /// Optional K3 accent mix override (0.0..=1.0)
    #[arg(long)]
    accent_mix: Option<f64>,

    /// Optional K4 floor reflection override (0.0..=1.0)
    #[arg(long)]
    floor_reflection: Option<f64>,

    /// floor-burst QUIC server address for live TimeUs resonance
    #[arg(long, default_value = "127.0.0.1:7880")]
    burst: SocketAddr,

    /// Run standalone without connecting to floor-burst
    #[arg(long)]
    no_burst: bool,

    /// club-field to join as a FieldSlave (`~<name>` or `@<owner>~<name>`; env DARK_NIGHT_FIELD_TARGET; auto-discovers via presence.List when omitted, `~hq` fallback)
    #[arg(long, value_name = "TARGET")]
    field: Option<night_core::ClubFieldTarget>,

    /// club-field QUIC address (env DARK_NIGHT_FIELD_ADDR, default `[::1]:7879`)
    #[arg(long, value_name = "SOCKET_ADDR")]
    field_addr: Option<SocketAddr>,

    /// Optional Chronista Hub EdDSA join_token for authorized club-field servers (prefer env DARK_NIGHT_FIELD_TOKEN / CLUB_FIELD_JOIN_TOKEN)
    #[arg(long, value_name = "JWT")]
    field_token: Option<String>,

    /// Run without joining club-field (same as DARK_NIGHT_FIELD=0)
    #[arg(long)]
    no_field: bool,

    /// Directory containing hot-reloadable .luau pattern scripts (defaults to patterns or bundled resource)
    #[arg(long)]
    patterns_dir: Option<PathBuf>,

    /// Optional initial pattern name substring (or 'off' to bypass scripts)
    #[arg(long)]
    pattern: Option<String>,

    /// Path to hot-reloadable story.kdl sequence file (defaults to stories/bunker_session.kdl or bundled resource)
    #[arg(long)]
    story: Option<PathBuf>,

    /// Start story.kdl playback automatically on launch
    #[arg(long)]
    autoplay: bool,

    /// Output path for live LPD8 performance capture ([G] key)
    #[arg(long)]
    capture_out: Option<PathBuf>,

    /// Render the active story.kdl deterministically on Metal GPU to an H.264 MP4 file and exit
    #[arg(long)]
    record: Option<PathBuf>,

    /// Frame rate for --record video export
    #[arg(long, default_value_t = 60)]
    fps: u32,

    /// Optional duration override in seconds for --record (defaults to story duration)
    #[arg(long)]
    record_duration: Option<f64>,

    /// Optional Apple Vision Pro UDP target (e.g. 192.168.1.50:7889) for live DNVP state sync
    #[arg(long)]
    vision_target: Option<SocketAddr>,

    /// Shared pairing token for authenticated DNVP v2 (88-byte HMAC-SHA256) sync (`DARK_NIGHT_VISION_TOKEN`)
    #[arg(long)]
    vision_token: Option<String>,

    /// Enable standalone 124 BPM demo resonance & showcase autoplay on launch
    #[arg(long)]
    demo: bool,

    /// Disable standalone demo resonance pulse when FloorBurst is disconnected
    #[arg(long)]
    no_demo: bool,

    /// UI display language override (`en`, `ja`, `de`; defaults to saved preference or `en`)
    #[arg(long)]
    lang: Option<String>,
}

fn configure_initial_surface(cli: &Cli) -> ControlSurfaceState {
    let mut surface = ControlSurfaceState::new();
    let cam_pad = match cli.camera {
        2 => Lpd8Pad::Camera2,
        3 => Lpd8Pad::Camera3,
        4 => Lpd8Pad::Camera4,
        _ => Lpd8Pad::Camera1,
    };
    surface.hit_pad(cam_pad, TimeUs(0));
    if let Some(v) = cli.main_intensity {
        surface.turn_knob(Lpd8Knob::CeilingIntensity, v);
    }
    if let Some(v) = cli.grid_density {
        surface.turn_knob(Lpd8Knob::GridDensity, v);
    }
    if let Some(v) = cli.accent_mix {
        surface.turn_knob(Lpd8Knob::AccentMix, v);
    }
    if let Some(v) = cli.floor_reflection {
        surface.turn_knob(Lpd8Knob::FloorReflection, v);
    }
    surface
}

#[cfg(target_os = "macos")]
mod macos_window {
    use std::net::{SocketAddr, UdpSocket};
    use std::time::{Duration, Instant};

    use anyhow::{Context, Result};
    use dark_night::burst_bridge::{
        BurstBridgeHandle, BurstUiNotification, spawn_floor_burst_bridge,
    };
    use dark_night::field_bridge::{
        FieldBridgeHandle, FieldUiNotification, resolve_field_config_with_token,
        spawn_club_field_bridge_from_config,
    };
    use dark_night::lnx_bridge::{BridgeUiNotification, LnxBridgeHandle, spawn_lnx_lpd8_bridge};
    use dark_night::prefs::{load_user_prefs_or_default, save_user_prefs};
    use dark_night::story_session::StorySession;
    use dark_night::{
        LiveKeyCommand, PatternKeyCommand, apply_live_key_command, apply_pattern_key_command,
        apply_scroll_sculpt, cursor_to_ceiling_and_accent, next_camera_pad,
    };
    use night_core::{
        AppLocale, ControlSurfaceState, DnvpPacket, FieldHudStatus, HudSnapshot,
        LiveResonanceSources, Lpd8InputEvent, Lpd8Knob, Lpd8Pad, ResonanceInput, ResonanceSource,
        SpaceBlueprint, SpacePatchOutcome, TimeUs, UserPrefs, apply_gear_event_to_surface,
        apply_vision_directive, derive_minilab_pad_colors, format_localized_hud_title_with_field,
        resolve_effective_resonance_with_field,
    };
    use night_rhi::metal::{MetalBunkerRenderer, MetalWindowSurface};
    use night_script::PatternBank;
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::keyboard::{KeyCode, PhysicalKey};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::{Window, WindowAttributes, WindowId};

    use super::{Cli, RuntimePaths};

    #[derive(Clone, Debug)]
    enum LiveAppEvent {
        Lnx(BridgeUiNotification),
        Burst(BurstUiNotification),
        Field(FieldUiNotification),
    }

    struct VisionUdpSender {
        udp: Option<(UdpSocket, SocketAddr)>,
        secret: Option<Vec<u8>>,
        seq: u64,
        flash_seq: u8,
        last_tracked_flash: Option<TimeUs>,
        last_send: Instant,
    }

    impl VisionUdpSender {
        fn new(target: Option<SocketAddr>, token: Option<String>, now: Instant) -> Self {
            let secret = token
                .or_else(|| std::env::var("DARK_NIGHT_VISION_TOKEN").ok())
                .map(|s| s.trim().as_bytes().to_vec())
                .filter(|b| !b.is_empty());
            let udp = target.and_then(|addr| {
                let bind_addr = if addr.is_ipv6() {
                    "[::]:0"
                } else {
                    "0.0.0.0:0"
                };
                match UdpSocket::bind(bind_addr) {
                    Ok(sock) => {
                        let _ = sock.set_nonblocking(true);
                        println!("[vision-sync] streaming DNVP packets to {addr}");
                        Some((sock, addr))
                    }
                    Err(err) => {
                        eprintln!("[vision-sync] failed to bind UDP socket: {err}");
                        None
                    }
                }
            });
            let initial_seq = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| (d.as_micros() as u64) << 12)
                .unwrap_or(0);
            Self {
                udp,
                secret,
                seq: initial_seq,
                flash_seq: 0,
                last_tracked_flash: None,
                last_send: now,
            }
        }

        fn emit(
            &mut self,
            surface: &ControlSurfaceState,
            resonance: &ResonanceInput,
            active_pattern: Option<usize>,
        ) {
            let Some((sock, target)) = &self.udp else {
                return;
            };
            if surface.last_flash_at != self.last_tracked_flash {
                self.last_tracked_flash = surface.last_flash_at;
                self.flash_seq = self.flash_seq.wrapping_add(1);
            }
            self.seq = self.seq.wrapping_add(1);
            let pat_idx = active_pattern.map(|i| i.min(254) as u8);
            let pkt =
                DnvpPacket::from_live_state(surface, resonance, pat_idx, self.seq, self.flash_seq);
            if let Some(secret) = self.secret.as_deref() {
                if let Some(signed) = pkt.to_signed_bytes(secret) {
                    let _ = sock.send_to(&signed, target);
                }
            } else {
                let _ = sock.send_to(&pkt.to_bytes(), target);
            }
            self.last_send = Instant::now();
        }
    }

    struct BunkerLiveApp {
        blueprint: SpaceBlueprint,
        renderer: MetalBunkerRenderer,
        surface_state: ControlSurfaceState,
        pattern_bank: PatternBank,
        story_session: StorySession,
        lnx_bridge: LnxBridgeHandle,
        burst_bridge: BurstBridgeHandle,
        field_bridge: FieldBridgeHandle,
        field_target: String,
        lpd8_connected: bool,
        burst_connected: bool,
        burst_disabled: bool,
        field_connected: bool,
        field_disabled: bool,
        /// HUD に最後に出した「Field に音楽信号あり」（遷移時だけタイトルを書き換える）
        field_signal_shown: bool,
        prefs: UserPrefs,
        prefs_path: std::path::PathBuf,
        mouse_left_dragging: bool,
        shift_pressed: bool,
        boot_instant: Instant,
        last_reload_poll: Instant,
        last_reported_error: Option<String>,
        last_story_error: Option<String>,
        vision_sender: VisionUdpSender,
        init_width: u32,
        init_height: u32,
        window: Option<Window>,
        metal_surface: Option<MetalWindowSurface>,
    }

    impl BunkerLiveApp {
        fn now_us(&self) -> TimeUs {
            let us = self
                .boot_instant
                .elapsed()
                .as_micros()
                .min(i64::MAX as u128) as i64;
            TimeUs(us)
        }

        fn active_camera_id(&self) -> &str {
            let cam_idx = self
                .surface_state
                .active_camera_index
                .min(self.blueprint.cameras.len().saturating_sub(1));
            self.blueprint
                .cameras
                .get(cam_idx)
                .map(|c| c.id.as_str())
                .unwrap_or("wide")
        }

        fn field_has_signal(&self) -> bool {
            self.field_connected && self.field_bridge.has_musical_signal()
        }

        fn active_resonance_source(&self) -> ResonanceSource {
            let quiet = ResonanceInput::default();
            LiveResonanceSources {
                burst_connected: self.burst_connected,
                burst_disabled: self.burst_disabled,
                burst: &quiet,
                field_connected: self.field_connected,
                field_disabled: self.field_disabled,
                field_has_signal: self.field_has_signal(),
                field: &quiet,
                demo_enabled: self.prefs.standalone_demo,
            }
            .active_source()
        }

        fn sample_effective_resonance(&self, now: TimeUs) -> ResonanceInput {
            let burst = self.burst_bridge.sample_resonance(now);
            let field = self.field_bridge.sample_resonance(now);
            let (cycle_pos, cycle_dur) = self.story_session.cycle_position_and_duration(now);
            resolve_effective_resonance_with_field(
                &LiveResonanceSources {
                    burst_connected: self.burst_connected,
                    burst_disabled: self.burst_disabled,
                    burst: &burst,
                    field_connected: self.field_connected,
                    field_disabled: self.field_disabled,
                    field_has_signal: self.field_has_signal(),
                    field: &field,
                    demo_enabled: self.prefs.standalone_demo,
                },
                now,
                cycle_pos,
                cycle_dur,
            )
        }

        fn publish_surface_to_bridges(&self) {
            self.burst_bridge.publish_surface(&self.surface_state);
            self.field_bridge.publish_surface(&self.surface_state);
        }

        fn sync_bridges_and_hud(&mut self) {
            let now = self.now_us();
            let resonance = self.sample_effective_resonance(now);
            let rig =
                self.pattern_bank
                    .evaluate_frame(&self.blueprint, &self.surface_state, &resonance);
            self.lnx_bridge.set_pad_colors(rig.pad_leds);
            self.lnx_bridge
                .set_minilab_pad_colors(derive_minilab_pad_colors(
                    &self.surface_state,
                    self.pattern_bank.active_index(),
                    self.pattern_bank.len(),
                ));
            self.publish_surface_to_bridges();
            self.vision_sender.emit(
                &self.surface_state,
                &resonance,
                self.pattern_bank.active_index(),
            );
            if let Some(win) = &self.window {
                win.set_title(&self.format_hud_title());
                win.request_redraw();
            }
        }

        fn format_hud_title(&self) -> String {
            let local_now = self.now_us();
            let story_badge = self.story_session.hud_badge(local_now);
            let snap = HudSnapshot {
                lpd8_connected: self.lpd8_connected,
                burst_connected: self.burst_connected,
                burst_disabled: self.burst_disabled,
                demo_active: self.active_resonance_source() == ResonanceSource::Demo,
                pattern_name: self.pattern_bank.active_name(),
                has_pattern_error: self.pattern_bank.last_error().is_some(),
                story_badge: &story_badge,
                camera_id: self.active_camera_id(),
                main_pct: (self
                    .surface_state
                    .effective_knob_unit(Lpd8Knob::CeilingIntensity)
                    * 100.0)
                    .round() as i32,
                density_pct: (self
                    .surface_state
                    .effective_knob_unit(Lpd8Knob::GridDensity)
                    * 100.0)
                    .round() as i32,
                accent_pct: (self.surface_state.effective_knob_unit(Lpd8Knob::AccentMix) * 100.0)
                    .round() as i32,
                floor_pct: (self
                    .surface_state
                    .effective_knob_unit(Lpd8Knob::FloorReflection)
                    * 100.0)
                    .round() as i32,
                blackout: self.surface_state.blackout,
            };
            let field = (self.field_connected && !self.field_disabled).then(|| FieldHudStatus {
                canonical: &self.field_target,
                has_signal: self.field_has_signal(),
            });
            format_localized_hud_title_with_field(self.prefs.locale, &snap, field)
        }
    }

    impl ApplicationHandler<LiveAppEvent> for BunkerLiveApp {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let attrs = WindowAttributes::default()
                .with_title(self.format_hud_title())
                .with_inner_size(LogicalSize::new(
                    f64::from(self.init_width),
                    f64::from(self.init_height),
                ));
            let win = match event_loop.create_window(attrs) {
                Ok(w) => w,
                Err(err) => {
                    eprintln!("failed to create window: {err}");
                    event_loop.exit();
                    return;
                }
            };
            let phys = win.inner_size();
            let handle = match win.window_handle() {
                Ok(h) => h,
                Err(err) => {
                    eprintln!("failed to get window handle: {err}");
                    event_loop.exit();
                    return;
                }
            };
            if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
                // SAFETY: winit provides a valid main-thread AppKit NSView NonNull pointer.
                match unsafe {
                    self.renderer.attach_edr_surface(
                        appkit.ns_view.as_ptr(),
                        phys.width,
                        phys.height,
                    )
                } {
                    Ok(ms) => self.metal_surface = Some(ms),
                    Err(err) => {
                        eprintln!("failed to attach EDR CAMetalLayer: {err}");
                        event_loop.exit();
                        return;
                    }
                }
            }
            win.request_redraw();
            self.window = Some(win);
        }

        fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: LiveAppEvent) {
            match event {
                LiveAppEvent::Lnx(BridgeUiNotification::Connected) => {
                    self.lpd8_connected = true;
                    self.sync_bridges_and_hud();
                }
                LiveAppEvent::Lnx(BridgeUiNotification::Disconnected) => {
                    self.lpd8_connected = false;
                    if self.surface_state.pitch_bend.abs() > 1e-6 {
                        self.surface_state.set_pitch_bend(0.0);
                        self.sync_bridges_and_hud();
                    } else if let Some(win) = &self.window {
                        win.set_title(&self.format_hud_title());
                    }
                }
                LiveAppEvent::Lnx(BridgeUiNotification::Input(Lpd8InputEvent::Knob {
                    knob,
                    normalized,
                })) => {
                    let local_now = self.now_us();
                    self.surface_state.turn_knob(knob, normalized);
                    self.story_session.on_knob(knob, normalized, local_now);
                    self.sync_bridges_and_hud();
                }
                LiveAppEvent::Lnx(BridgeUiNotification::Input(Lpd8InputEvent::Pad(pad))) => {
                    let local_now = self.now_us();
                    let surface_playhead = self.burst_bridge.playhead_at(local_now);
                    self.surface_state.hit_pad(pad, surface_playhead);
                    self.story_session.on_pad(pad, local_now);
                    self.sync_bridges_and_hud();
                }
                LiveAppEvent::Lnx(BridgeUiNotification::GearInput(ev)) => {
                    let local_now = self.now_us();
                    let surface_playhead = self.burst_bridge.playhead_at(local_now);
                    let outcome =
                        apply_gear_event_to_surface(&mut self.surface_state, ev, surface_playhead);
                    match outcome {
                        SpacePatchOutcome::NoOp => {}
                        SpacePatchOutcome::SurfaceChanged | SpacePatchOutcome::CueTriggered => {
                            if let night_core::GearControlEvent::PadPress { index: 0..=7, .. } = ev
                            {
                                let pads = [
                                    Lpd8Pad::Camera1,
                                    Lpd8Pad::Camera2,
                                    Lpd8Pad::Camera3,
                                    Lpd8Pad::Camera4,
                                    Lpd8Pad::Blackout,
                                    Lpd8Pad::Flash,
                                    Lpd8Pad::SendCue,
                                    Lpd8Pad::ReleaseOverrides,
                                ];
                                if let Some(&pad) = pads.get(usize::from(match ev {
                                    night_core::GearControlEvent::PadPress { index, .. } => index,
                                    _ => 255,
                                })) {
                                    self.story_session.on_pad(pad, local_now);
                                }
                            }
                            self.sync_bridges_and_hud();
                        }
                        SpacePatchOutcome::SelectPattern(idx) => {
                            if idx < self.pattern_bank.len() {
                                let _ = self.pattern_bank.select_index(Some(idx));
                                self.sync_bridges_and_hud();
                            }
                        }
                        SpacePatchOutcome::StepPattern(delta) => {
                            let count = self.pattern_bank.len() as i32;
                            if count > 0 {
                                let cur = self
                                    .pattern_bank
                                    .active_index()
                                    .map(|i| i as i32)
                                    .unwrap_or(0);
                                let next = (cur + delta).rem_euclid(count) as usize;
                                let _ = self.pattern_bank.select_index(Some(next));
                                self.sync_bridges_and_hud();
                            }
                        }
                    }
                }
                LiveAppEvent::Burst(BurstUiNotification::Connected) => {
                    self.burst_connected = true;
                    if let Some(win) = &self.window {
                        win.set_title(&self.format_hud_title());
                        win.request_redraw();
                    }
                }
                LiveAppEvent::Burst(BurstUiNotification::Disconnected) => {
                    self.burst_connected = false;
                    if let Some(win) = &self.window {
                        win.set_title(&self.format_hud_title());
                    }
                }
                LiveAppEvent::Burst(BurstUiNotification::SignalTick) => {
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                }
                LiveAppEvent::Field(FieldUiNotification::Connected) => {
                    self.field_target = self.field_bridge.target_canonical();
                    self.field_connected = true;
                    self.field_signal_shown = self.field_has_signal();
                    if let Some(win) = &self.window {
                        win.set_title(&self.format_hud_title());
                        win.request_redraw();
                    }
                }
                LiveAppEvent::Field(FieldUiNotification::Disconnected) => {
                    self.field_connected = false;
                    self.field_signal_shown = false;
                    if let Some(win) = &self.window {
                        win.set_title(&self.format_hud_title());
                    }
                }
                LiveAppEvent::Field(FieldUiNotification::SignalTick) => {
                    // 空 Field → 信号あり の遷移でだけ HUD バッジ（+Demo の有無）を書き換える
                    let has_signal = self.field_has_signal();
                    let refresh_title = has_signal != self.field_signal_shown;
                    self.field_signal_shown = has_signal;
                    if let Some(win) = &self.window {
                        if refresh_title {
                            win.set_title(&self.format_hud_title());
                        }
                        win.request_redraw();
                    }
                }
                LiveAppEvent::Field(FieldUiNotification::VisionDirective(directive)) => {
                    let local_now = self.now_us();
                    let surface_playhead = self.burst_bridge.playhead_at(local_now);
                    if apply_vision_directive(
                        &mut self.surface_state,
                        &self.blueprint,
                        &directive,
                        surface_playhead,
                    ) {
                        self.sync_bridges_and_hud();
                    }
                }
            }
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            _window_id: WindowId,
            event: WindowEvent,
        ) {
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(new_size) => {
                    if let Some(ms) = &self.metal_surface {
                        self.renderer
                            .resize_surface(ms, new_size.width, new_size.height);
                    }
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                }
                WindowEvent::ModifiersChanged(mods) => {
                    self.shift_pressed = mods.state().shift_key();
                }
                WindowEvent::MouseInput { state, button, .. } => match button {
                    MouseButton::Left => {
                        self.mouse_left_dragging = state == ElementState::Pressed;
                    }
                    MouseButton::Right if state == ElementState::Pressed => {
                        let local_now = self.now_us();
                        let surface_playhead = self.burst_bridge.playhead_at(local_now);
                        let pad = next_camera_pad(
                            self.surface_state.active_camera_index,
                            self.blueprint.cameras.len(),
                        );
                        self.surface_state.hit_pad(pad, surface_playhead);
                        self.story_session.on_pad(pad, local_now);
                        self.sync_bridges_and_hud();
                    }
                    _ => {}
                },
                WindowEvent::CursorMoved { position, .. } if self.mouse_left_dragging => {
                    let (w, h) = self
                        .window
                        .as_ref()
                        .map(|win| {
                            let sz = win.inner_size();
                            (sz.width, sz.height)
                        })
                        .unwrap_or((self.init_width, self.init_height));
                    let (ceiling, accent) =
                        cursor_to_ceiling_and_accent(position.x, position.y, w, h);
                    let local_now = self.now_us();
                    self.surface_state
                        .turn_knob(Lpd8Knob::CeilingIntensity, ceiling);
                    self.surface_state.turn_knob(Lpd8Knob::AccentMix, accent);
                    self.story_session
                        .on_knob(Lpd8Knob::CeilingIntensity, ceiling, local_now);
                    self.story_session
                        .on_knob(Lpd8Knob::AccentMix, accent, local_now);
                    self.sync_bridges_and_hud();
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let (dx, dy) = match delta {
                        MouseScrollDelta::LineDelta(lx, ly) => (f64::from(lx), f64::from(ly)),
                        MouseScrollDelta::PixelDelta(px) => (px.x / 24.0, px.y / 24.0),
                    };
                    let local_now = self.now_us();
                    apply_scroll_sculpt(&mut self.surface_state, dx, dy);
                    let dens = self
                        .surface_state
                        .effective_knob_unit(Lpd8Knob::GridDensity);
                    let temp = self
                        .surface_state
                        .effective_knob_unit(Lpd8Knob::ColorTemperature);
                    self.story_session
                        .on_knob(Lpd8Knob::GridDensity, dens, local_now);
                    self.story_session
                        .on_knob(Lpd8Knob::ColorTemperature, temp, local_now);
                    self.sync_bridges_and_hud();
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    match event.physical_key {
                        PhysicalKey::Code(KeyCode::Tab) => {
                            let local_now = self.now_us();
                            let pat_cmd = if self.shift_pressed {
                                PatternKeyCommand::Prev
                            } else {
                                PatternKeyCommand::Next
                            };
                            apply_pattern_key_command(&mut self.pattern_bank, pat_cmd);
                            self.story_session
                                .on_pattern(self.pattern_bank.active_name(), local_now);
                            self.sync_bridges_and_hud();
                            return;
                        }
                        PhysicalKey::Code(KeyCode::Digit0) => {
                            let local_now = self.now_us();
                            apply_pattern_key_command(
                                &mut self.pattern_bank,
                                PatternKeyCommand::Bypass,
                            );
                            self.story_session
                                .on_pattern(self.pattern_bank.active_name(), local_now);
                            self.sync_bridges_and_hud();
                            return;
                        }
                        PhysicalKey::Code(KeyCode::KeyP) => {
                            let local_now = self.now_us();
                            let playing = self
                                .story_session
                                .toggle_play_with_surface(local_now, &mut self.surface_state);
                            println!("[story] {}", if playing { "playing" } else { "paused" });
                            self.sync_bridges_and_hud();
                            return;
                        }
                        PhysicalKey::Code(KeyCode::Backspace) => {
                            let local_now = self.now_us();
                            self.story_session
                                .rewind(local_now, &mut self.surface_state);
                            println!("[story] rewound to 0.0s");
                            self.sync_bridges_and_hud();
                            return;
                        }
                        PhysicalKey::Code(KeyCode::KeyG) => {
                            let local_now = self.now_us();
                            let pat_name = self.pattern_bank.active_name().to_string();
                            let cam_id = self.active_camera_id().to_string();
                            match self.story_session.toggle_capture(
                                local_now,
                                &pat_name,
                                &cam_id,
                                &mut self.surface_state,
                            ) {
                                Ok(None) => {
                                    println!(
                                        "[capture] REC started — perform on LPD8 / keys, press [G] again to save KDL"
                                    );
                                }
                                Ok(Some(saved)) => {
                                    println!(
                                        "[capture] saved story KDL to '{}' — press [P] to replay!",
                                        saved.display()
                                    );
                                }
                                Err(err) => {
                                    eprintln!("[capture error] {err}");
                                }
                            }
                            self.sync_bridges_and_hud();
                            return;
                        }
                        PhysicalKey::Code(KeyCode::KeyD) => {
                            self.prefs.standalone_demo = !self.prefs.standalone_demo;
                            let _ = save_user_prefs(&self.prefs_path, self.prefs);
                            println!(
                                "[demo] standalone pulse {}",
                                if self.prefs.standalone_demo {
                                    "ON (124 BPM)"
                                } else {
                                    "OFF"
                                }
                            );
                            self.sync_bridges_and_hud();
                            return;
                        }
                        PhysicalKey::Code(KeyCode::KeyL) => {
                            self.prefs.locale = self.prefs.locale.next();
                            let _ = save_user_prefs(&self.prefs_path, self.prefs);
                            println!(
                                "[language] {} ({})",
                                self.prefs.locale.display_name(),
                                self.prefs.locale.code()
                            );
                            self.sync_bridges_and_hud();
                            return;
                        }
                        _ => {}
                    }
                    let cmd = match event.physical_key {
                        PhysicalKey::Code(KeyCode::Escape) => {
                            event_loop.exit();
                            return;
                        }
                        PhysicalKey::Code(KeyCode::Digit1) => Some(LiveKeyCommand::Camera1),
                        PhysicalKey::Code(KeyCode::Digit2) => Some(LiveKeyCommand::Camera2),
                        PhysicalKey::Code(KeyCode::Digit3) => Some(LiveKeyCommand::Camera3),
                        PhysicalKey::Code(KeyCode::Digit4) => Some(LiveKeyCommand::Camera4),
                        PhysicalKey::Code(KeyCode::KeyB) => Some(LiveKeyCommand::ToggleBlackout),
                        PhysicalKey::Code(KeyCode::Space | KeyCode::KeyF) => {
                            Some(LiveKeyCommand::TriggerFlash)
                        }
                        PhysicalKey::Code(KeyCode::KeyC) => Some(LiveKeyCommand::SendCue),
                        PhysicalKey::Code(KeyCode::KeyR) => Some(LiveKeyCommand::ReleaseOverrides),
                        PhysicalKey::Code(KeyCode::ArrowUp) => {
                            Some(LiveKeyCommand::MainIntensityUp)
                        }
                        PhysicalKey::Code(KeyCode::ArrowDown) => {
                            Some(LiveKeyCommand::MainIntensityDown)
                        }
                        PhysicalKey::Code(KeyCode::ArrowRight) => {
                            Some(LiveKeyCommand::GridDensityUp)
                        }
                        PhysicalKey::Code(KeyCode::ArrowLeft) => {
                            Some(LiveKeyCommand::GridDensityDown)
                        }
                        PhysicalKey::Code(KeyCode::BracketRight) => {
                            Some(LiveKeyCommand::AccentMixUp)
                        }
                        PhysicalKey::Code(KeyCode::BracketLeft) => {
                            Some(LiveKeyCommand::AccentMixDown)
                        }
                        PhysicalKey::Code(KeyCode::Equal) => {
                            Some(LiveKeyCommand::FloorReflectionUp)
                        }
                        PhysicalKey::Code(KeyCode::Minus) => {
                            Some(LiveKeyCommand::FloorReflectionDown)
                        }
                        PhysicalKey::Code(KeyCode::Period) => Some(LiveKeyCommand::ColorTempCooler),
                        PhysicalKey::Code(KeyCode::Comma) => Some(LiveKeyCommand::ColorTempWarmer),
                        _ => None,
                    };
                    if let Some(c) = cmd {
                        let local_now = self.now_us();
                        let surface_playhead = self.burst_bridge.playhead_at(local_now);
                        apply_live_key_command(&mut self.surface_state, c, surface_playhead);
                        self.story_session
                            .on_live_key_command(c, &self.surface_state, local_now);
                        self.sync_bridges_and_hud();
                    }
                }
                WindowEvent::RedrawRequested => {
                    if let (Some(win), Some(ms)) = (&self.window, &self.metal_surface) {
                        let mut refresh_hud = false;
                        if self.last_reload_poll.elapsed() >= Duration::from_millis(250) {
                            self.last_reload_poll = Instant::now();
                            let reloaded = self.pattern_bank.poll_hot_reload();
                            let cur_err = self.pattern_bank.last_error().map(str::to_string);
                            if reloaded {
                                println!(
                                    "[hot-reload] active pattern: '{}'",
                                    self.pattern_bank.active_name()
                                );
                                refresh_hud = true;
                            } else if cur_err != self.last_reported_error {
                                if let Some(e) = &cur_err {
                                    eprintln!("[luau error] {e}");
                                }
                                refresh_hud = true;
                            }
                            self.last_reported_error = cur_err;

                            let story_reloaded = self.story_session.poll_hot_reload();
                            let cur_story_err = self.story_session.last_error().map(str::to_string);
                            if story_reloaded {
                                println!("[hot-reload] story reloaded");
                                refresh_hud = true;
                            } else if cur_story_err != self.last_story_error {
                                if let Some(e) = &cur_story_err {
                                    eprintln!("[story error] {e}");
                                }
                                refresh_hud = true;
                            }
                            self.last_story_error = cur_story_err;

                            if self.story_session.is_playing() || self.story_session.is_recording()
                            {
                                refresh_hud = true;
                            }
                        }

                        let size = win.inner_size();
                        let now = self.now_us();
                        let live_playhead = self.burst_bridge.playhead_at(now);
                        if self.story_session.tick_with_surface_clock(
                            now,
                            live_playhead,
                            &self.blueprint,
                            &mut self.surface_state,
                            &mut self.pattern_bank,
                        ) {
                            self.publish_surface_to_bridges();
                        }
                        let resonance = self.sample_effective_resonance(now);
                        if refresh_hud {
                            win.set_title(&self.format_hud_title());
                        }
                        let aspect = (size.width.max(1) as f32) / (size.height.max(1) as f32);
                        let rig = self.pattern_bank.evaluate_frame(
                            &self.blueprint,
                            &self.surface_state,
                            &resonance,
                        );
                        self.lnx_bridge.set_pad_colors(rig.pad_leds);
                        self.lnx_bridge
                            .set_minilab_pad_colors(derive_minilab_pad_colors(
                                &self.surface_state,
                                self.pattern_bank.active_index(),
                                self.pattern_bank.len(),
                            ));
                        if self.vision_sender.last_send.elapsed() >= Duration::from_millis(16) {
                            self.vision_sender.emit(
                                &self.surface_state,
                                &resonance,
                                self.pattern_bank.active_index(),
                            );
                        }
                        let (u, rig_buf) = rig.to_gpu_buffers(
                            &self.blueprint,
                            &self.surface_state,
                            &resonance,
                            aspect,
                        );
                        if let Err(err) = self.renderer.render_to_edr_surface_with_rig(
                            ms,
                            size.width,
                            size.height,
                            u.as_bytes(),
                            rig_buf.as_bytes(),
                            0.48,
                        ) {
                            eprintln!("Metal frame error: {err}");
                        }
                        win.request_redraw();
                    }
                }
                _ => {}
            }
        }
    }

    pub fn run_live_window(
        cli: &Cli,
        paths: &RuntimePaths,
        surface: ControlSurfaceState,
    ) -> Result<()> {
        let raw = std::fs::read_to_string(&paths.club)
            .with_context(|| format!("failed to read club blueprint: {}", paths.club.display()))?;
        let blueprint =
            SpaceBlueprint::parse_kdl(&raw).context("failed to parse club blueprint")?;
        let renderer = MetalBunkerRenderer::new(
            &paths.shaders_dir.join("bunker_scene.slang"),
            &paths.shaders_dir.join("hdr_post.slang"),
        )
        .context("failed to initialize MetalBunkerRenderer")?;

        let mut pattern_bank =
            PatternBank::load_dir(&paths.patterns_dir).unwrap_or_else(|_| PatternBank::empty());
        if let Some(q) = &cli.pattern {
            let _ = pattern_bank.select_by_query(q);
        }

        let mut prefs = load_user_prefs_or_default(&paths.preferences_path);
        if let Some(raw_lang) = &cli.lang
            && let Some(parsed) = AppLocale::from_code(raw_lang)
        {
            prefs.locale = parsed;
        }
        if cli.demo {
            prefs.standalone_demo = true;
        } else if cli.no_demo {
            prefs.standalone_demo = false;
        }

        println!(
            "DarkNight Live EDR Window on '{}' | Lang: {} | Pattern: '{}' ({} loaded) | Controls: [Drag] Sculpt, [Scroll] Density/Temp, [RightClick/1-4] Camera, [D] Demo, [L] EN/JA/DE, [P] Story, [G] Capture, [Tab] Pattern, [B] Blackout, [Space] Flash, [R] Release",
            renderer.device_name(),
            prefs.locale.display_name(),
            pattern_bank.active_name(),
            pattern_bank.len()
        );

        let event_loop = EventLoop::<LiveAppEvent>::with_user_event()
            .build()
            .context("failed to create winit EventLoop")?;
        event_loop.set_control_flow(ControlFlow::Poll);
        let boot_instant = Instant::now();
        let proxy_lnx = event_loop.create_proxy();
        let initial_leds = pattern_bank
            .evaluate_frame(&blueprint, &surface, &ResonanceInput::default())
            .pad_leds;
        let lnx_bridge = spawn_lnx_lpd8_bridge(initial_leds, move |ev| {
            let _ = proxy_lnx.send_event(LiveAppEvent::Lnx(ev));
        });
        let burst_bridge = if cli.no_burst {
            BurstBridgeHandle::disabled(surface.clone())
        } else {
            let proxy_burst = event_loop.create_proxy();
            spawn_floor_burst_bridge(
                cli.burst,
                blueprint.clone(),
                surface.clone(),
                boot_instant,
                move |ev| {
                    let _ = proxy_burst.send_event(LiveAppEvent::Burst(ev));
                },
            )
        };

        let field_resolution = resolve_field_config_with_token(
            cli.field.clone(),
            cli.field_addr,
            cli.field_token.clone(),
            cli.no_field,
            &|key| std::env::var(key).ok(),
        );
        for warning in &field_resolution.warnings {
            eprintln!("[field] {warning}");
        }
        let field_config = field_resolution.config;
        let field_target = field_config.target.canonical();
        let field_bridge = if field_config.enabled {
            let proxy_field = event_loop.create_proxy();
            spawn_club_field_bridge_from_config(
                &field_config,
                blueprint.clone(),
                surface.clone(),
                boot_instant,
                move |ev| {
                    let _ = proxy_field.send_event(LiveAppEvent::Field(ev));
                },
            )
        } else {
            FieldBridgeHandle::disabled(surface.clone(), field_config.target.clone())
        };

        let initial_autoplay = cli.autoplay || cli.demo;
        let story_session = StorySession::load_optional(
            Some(paths.story.clone()),
            paths.capture_out.clone(),
            initial_autoplay,
            TimeUs(0),
        );

        let mut app = BunkerLiveApp {
            blueprint,
            renderer,
            surface_state: surface,
            pattern_bank,
            story_session,
            lnx_bridge,
            burst_bridge,
            field_bridge,
            field_target,
            lpd8_connected: false,
            burst_connected: false,
            burst_disabled: cli.no_burst,
            field_connected: false,
            field_disabled: !field_config.enabled,
            field_signal_shown: false,
            prefs,
            prefs_path: paths.preferences_path.clone(),
            mouse_left_dragging: false,
            shift_pressed: false,
            boot_instant,
            last_reload_poll: boot_instant,
            last_reported_error: None,
            last_story_error: None,
            vision_sender: VisionUdpSender::new(
                cli.vision_target,
                cli.vision_token.clone(),
                boot_instant,
            ),
            init_width: cli.width,
            init_height: cli.height,
            window: None,
            metal_surface: None,
        };
        event_loop.run_app(&mut app).context("event loop error")?;
        Ok(())
    }
}

fn main() -> Result<()> {
    let raw_args: Vec<std::ffi::OsString> = std::env::args_os()
        .enumerate()
        .filter(|(idx, arg)| *idx == 0 || !arg.to_string_lossy().starts_with("-psn_"))
        .map(|(_, arg)| arg)
        .collect();
    let cli = Cli::parse_from(raw_args);
    let exe_path = std::env::current_exe().ok();
    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    let paths = resolve_runtime_paths(
        exe_path.as_deref(),
        home_dir.as_deref(),
        &RuntimePathOverrides {
            club: cli.club.clone(),
            shaders_dir: cli.shaders_dir.clone(),
            patterns_dir: cli.patterns_dir.clone(),
            story: cli.story.clone(),
            capture_out: cli.capture_out.clone(),
        },
    );
    let inspection = inspect_bunker_path(&paths.club)?;

    if cli.check {
        println!(
            "DarkNight check ok: club='{}' cameras={} entities={} passes={}",
            inspection.blueprint.name,
            inspection.blueprint.cameras.len(),
            inspection.blueprint.entities.len(),
            inspection.compiled_graph.execution_order.join(" -> ")
        );
        return Ok(());
    }

    let surface = configure_initial_surface(&cli);

    #[cfg(target_os = "macos")]
    {
        if let Some(out_mp4) = &cli.record {
            let stats = dark_night::video_export::export_story_mp4(
                &dark_night::video_export::VideoExportConfig {
                    club_path: paths.club.clone(),
                    shaders_dir: paths.shaders_dir.clone(),
                    patterns_dir: paths.patterns_dir.clone(),
                    initial_pattern: cli.pattern.clone(),
                    story_path: paths.story.clone(),
                    out_mp4: out_mp4.clone(),
                    width: cli.width,
                    height: cli.height,
                    fps: cli.fps,
                    duration_override_sec: cli.record_duration,
                    initial_surface: surface,
                },
            )?;
            println!(
                "Saved Metal GPU MP4 video: {} ({}x{} @ {}fps, {:.1}s, {} frames)",
                out_mp4.display(),
                stats.width,
                stats.height,
                stats.fps,
                stats.duration_sec,
                stats.rendered_frames
            );
            return Ok(());
        }
        if let Some(out_png) = &cli.dump_frame {
            if let Some(pat_query) = &cli.pattern {
                let mut bank = night_script::PatternBank::load_dir(&paths.patterns_dir)?;
                let _ = bank.select_by_query(pat_query);
                dark_night::render_bunker_png_with_bank(
                    &paths.club,
                    &paths.shaders_dir,
                    out_png,
                    cli.width,
                    cli.height,
                    &surface,
                    &night_core::ResonanceInput::default(),
                    &mut bank,
                )?;
            } else {
                dark_night::render_bunker_png(
                    &paths.club,
                    &paths.shaders_dir,
                    out_png,
                    cli.width,
                    cli.height,
                    &surface,
                    &night_core::ResonanceInput::default(),
                )?;
            }
            println!("Saved Metal GPU frame: {}", out_png.display());
            return Ok(());
        }
        macos_window::run_live_window(&cli, &paths, surface)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (
            &paths.shaders_dir,
            &cli.dump_frame,
            cli.width,
            cli.height,
            cli.burst,
            cli.no_burst,
            &cli.field,
            cli.field_addr,
            &cli.field_token,
            cli.no_field,
            &paths.patterns_dir,
            &cli.pattern,
            &paths.story,
            cli.autoplay,
            &paths.capture_out,
            &cli.record,
            cli.fps,
            cli.record_duration,
            cli.vision_target,
            &cli.vision_token,
            cli.demo,
            cli.no_demo,
            &cli.lang,
            &surface,
        );
        println!(
            "DarkNight ready (headless): club='{}' passes={}",
            inspection.blueprint.name,
            inspection.compiled_graph.execution_order.join(" -> ")
        );
        Ok(())
    }
}
