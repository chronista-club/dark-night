// Action: mem_1CiCXmYmkiPEX9Fz33J2Vw (SSOT Direct Cutover: mem_1CiBoJfWAz2HpqqSsT4zsL)
// Spec: docs/spec/11-club-field-resonance.md (REQ-FLD-001, REQ-FLD-002, REQ-FLD-003)

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use club_field::client::FieldSlave;
use club_field::core::{FieldKey, Place};
use club_field::host::Host;
use club_field::protocol::FieldServer;
use club_field::runtime::FieldHandle;
use dark_night::field_bridge::{
    ClubFieldBridgeConfig, DEFAULT_FIELD_ADDR, FieldBridgeHandle, FieldUiNotification,
    resolve_field_config, resolve_field_config_with_token, spawn_club_field_bridge,
    spawn_club_field_bridge_auto_with_retry, spawn_club_field_bridge_from_config_with_retry,
    spawn_club_field_bridge_with_retry,
};
use dark_night::{LiveKeyCommand, apply_live_key_command};
use night_core::{
    ClubFieldTarget, ControlSurfaceState, FieldVisionDirective, SOUND_BASS_SLOT, SOUND_DRUMS_SLOT,
    SOUND_GUITAR_SLOT, SOUND_KBD_SLOT, SpaceBlueprint, TimeUs, VISION_CAMERA_SLOT,
    VISION_LIGHT_SLOT, apply_vision_directive,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;

// ───────────────────────── REQ-FLD-001: 接続設定 ─────────────────────────

fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |key| {
        pairs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.to_string())
    }
}

#[test]
fn req_fld_001_config_defaults_to_auto_discover_with_hq_fallback_on_ipv6_loopback() {
    let r = resolve_field_config(None, None, false, &env_of(&[]));
    assert!(r.warnings.is_empty());
    assert!(r.config.is_auto_discover());
    assert_eq!(
        r.config,
        ClubFieldBridgeConfig {
            enabled: true,
            addr: DEFAULT_FIELD_ADDR.parse().unwrap(),
            pinned_target: None,
            target: ClubFieldTarget::default_hq(),
            join_token: None,
        }
    );
    assert_eq!(r.config.addr, "[::1]:7879".parse::<SocketAddr>().unwrap());
}

#[test]
fn req_fld_001_config_prefers_cli_over_env_over_default_and_redacts_token() {
    let env = env_of(&[
        ("DARK_NIGHT_FIELD_ADDR", "[::1]:9000"),
        ("DARK_NIGHT_FIELD_TARGET", "@anycreative~anycreative-hq"),
        ("CLUB_FIELD_JOIN_TOKEN", "club-secret-jwt"),
    ]);
    let from_env = resolve_field_config_with_token(None, None, None, false, &env);
    assert_eq!(from_env.config.addr, "[::1]:9000".parse().unwrap());
    assert_eq!(
        from_env.config.target.canonical(),
        "@anycreative~anycreative-hq"
    );
    assert_eq!(
        from_env.config.join_token.as_deref(),
        Some("club-secret-jwt")
    );
    assert!(
        !format!("{:?}", from_env.config).contains("club-secret-jwt"),
        "Debug must redact join_token"
    );
    assert!(from_env.warnings.is_empty());

    let env_dn = env_of(&[
        ("DARK_NIGHT_FIELD_TOKEN", "dn-secret-jwt"),
        ("CLUB_FIELD_JOIN_TOKEN", "club-secret-jwt"),
    ]);
    let from_dn_env = resolve_field_config_with_token(None, None, None, false, &env_dn);
    assert_eq!(
        from_dn_env.config.join_token.as_deref(),
        Some("dn-secret-jwt")
    );

    let from_cli = resolve_field_config_with_token(
        Some(ClubFieldTarget::parse("〜live").unwrap()),
        Some("127.0.0.1:7999".parse().unwrap()),
        Some("cli-secret-jwt".to_string()),
        false,
        &env_dn,
    );
    assert_eq!(from_cli.config.addr, "127.0.0.1:7999".parse().unwrap());
    assert_eq!(from_cli.config.target.canonical(), "~live");
    assert_eq!(
        from_cli.config.join_token.as_deref(),
        Some("cli-secret-jwt")
    );
    assert!(!format!("{:?}", from_cli.config).contains("cli-secret-jwt"));
    assert!(from_cli.config.enabled);

    let empty_token = resolve_field_config_with_token(
        None,
        None,
        Some("   ".to_string()),
        false,
        &env_of(&[("CLUB_FIELD_JOIN_TOKEN", "")]),
    );
    assert_eq!(empty_token.config.join_token, None);
}

#[test]
fn req_fld_001_invalid_env_values_including_room_hash_warn_and_fall_back_to_defaults() {
    let env = env_of(&[
        ("DARK_NIGHT_FIELD_ADDR", "not-an-addr"),
        ("DARK_NIGHT_FIELD_TARGET", "#hq"),
    ]);
    let r = resolve_field_config(None, None, false, &env);
    assert_eq!(r.config.addr, DEFAULT_FIELD_ADDR.parse().unwrap());
    assert!(r.config.is_auto_discover());
    assert_eq!(r.config.target, ClubFieldTarget::default_hq());
    assert_eq!(r.warnings.len(), 2, "{:?}", r.warnings);
    assert!(
        r.warnings.iter().any(|w| w.contains("Room")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn req_fld_001_no_field_flag_or_env_zero_disables() {
    assert!(
        !resolve_field_config(None, None, true, &env_of(&[]))
            .config
            .enabled
    );
    assert!(
        !resolve_field_config(None, None, false, &env_of(&[("DARK_NIGHT_FIELD", "0")]))
            .config
            .enabled
    );
    assert!(
        resolve_field_config(None, None, false, &env_of(&[("DARK_NIGHT_FIELD", "1")]))
            .config
            .enabled
    );
}

#[test]
fn req_fld_003_disabled_handle_spawns_nothing_and_samples_standby() {
    let handle =
        FieldBridgeHandle::disabled(ControlSurfaceState::new(), ClubFieldTarget::default_hq());
    assert!(!handle.is_connected());
    assert!(!handle.has_musical_signal());
    assert_eq!(handle.target_canonical(), "~hq");
    handle.publish_surface(&ControlSurfaceState::new());
    let r = handle.sample_resonance(TimeUs(1_234));
    assert_eq!(r.playhead_time_us, TimeUs(1_234));
    assert_eq!(r.energy_rms, 0.0);
    let start = Instant::now();
    drop(handle);
    assert!(start.elapsed() < Duration::from_millis(50));
}

// ──────────── REQ-FLD-002 & REQ-FLD-003: 実 QUIC 統一 SSOT 双方向同期 ────────────

fn bunker() -> SpaceBlueprint {
    let kdl = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl"),
    )
    .expect("read bunker.kdl");
    SpaceBlueprint::parse_kdl(&kdl).expect("parse bunker.kdl")
}

fn hq_key() -> FieldKey {
    FieldKey::new("", "hq")
}

async fn start_field(listen: &str) -> (FieldHandle, FieldServer) {
    let host = Arc::new(Host::new());
    let field = host.create(hq_key(), Place::Local, 1).expect("create ~hq");
    let server = FieldServer::start(host, listen)
        .await
        .expect("start FieldServer");
    (field, server)
}

async fn restart_field_on(addr: SocketAddr) -> (FieldHandle, FieldServer) {
    let start = Instant::now();
    loop {
        let host = Arc::new(Host::new());
        let field = host.create(hq_key(), Place::Local, 1).unwrap();
        match FieldServer::start(host, &addr.to_string()).await {
            Ok(server) => return (field, server),
            Err(err) => {
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "could not rebind {addr}: {err}"
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

async fn wait_for(
    rx: &mut mpsc::UnboundedReceiver<FieldUiNotification>,
    want: FieldUiNotification,
    within: Duration,
) {
    tokio::time::timeout(within, async {
        while let Some(ev) = rx.recv().await {
            if ev == want {
                return;
            }
        }
        panic!("notification channel closed before {want:?}");
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {want:?}"));
}

async fn wait_for_vision_directive(
    rx: &mut mpsc::UnboundedReceiver<FieldUiNotification>,
    within: Duration,
) -> FieldVisionDirective {
    tokio::time::timeout(within, async {
        while let Some(ev) = rx.recv().await {
            if let FieldUiNotification::VisionDirective(dir) = ev {
                return dir;
            }
        }
        panic!("notification channel closed before VisionDirective");
    })
    .await
    .expect("timed out waiting for VisionDirective")
}

async fn eventually(within: Duration, mut check: impl FnMut() -> bool, what: &str) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < within, "timed out: {what}");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

fn now_us(boot: Instant) -> TimeUs {
    TimeUs(boot.elapsed().as_micros() as i64)
}

fn slot_json(slave: &FieldSlave, slot: &str) -> Option<Value> {
    slave
        .get(slot)
        .and_then(|s| serde_json::from_slice(&s.payload).ok())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn req_fld_003_ssot_four_stems_and_bidirectional_vision_sync_across_ladyland_lnx_and_darknight()
 {
    let (field, server) = start_field("[::1]:0").await;
    let addr = server.local_addr();
    let bp = bunker();

    // 入場前に古い .cue (seq=41) が Field に置かれている
    field
        .set(
            ".cue",
            json!({"seq": 41, "kind": "drop", "label": "ladyland"}),
        )
        .await
        .unwrap();

    // 模擬 Ladyland と模擬 Lnx Create が同じ ~hq に入場
    let ladyland = FieldSlave::join(addr, &hq_key())
        .await
        .expect("mock Ladyland join");
    let lnx = FieldSlave::join(addr, &hq_key())
        .await
        .expect("mock Lnx Create join");

    // 入場前のローカル SendCue は送出しない
    let mut surface = ControlSurfaceState::new();
    apply_live_key_command(&mut surface, LiveKeyCommand::SendCue, TimeUs(10_000));
    let boot = Instant::now();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let bridge = spawn_club_field_bridge(
        addr,
        ClubFieldTarget::default_hq(),
        bp.clone(),
        surface.clone(),
        boot,
        move |ev| {
            let _ = ev_tx.send(ev);
        },
    );

    wait_for(
        &mut ev_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    assert!(bridge.is_connected());
    assert_eq!(field.status().await.unwrap().visitors, 3);

    // 1. 初回 Join 直後: vision.camera と vision.light が合流し、旧 camera/ceiling/floor は一切存在しない
    eventually(
        Duration::from_secs(2),
        || {
            slot_json(&lnx, VISION_CAMERA_SLOT).is_some()
                && slot_json(&lnx, VISION_LIGHT_SLOT).is_some()
        },
        "initial vision.camera and vision.light",
    )
    .await;
    assert_eq!(slot_json(&lnx, VISION_CAMERA_SLOT).unwrap()["rig"], "wide");
    let init_light = slot_json(&lnx, VISION_LIGHT_SLOT).unwrap();
    assert_eq!(init_light["blackout"], false);
    assert_eq!(init_light["released"], true);
    assert!(slot_json(&lnx, "camera").is_none());
    assert!(slot_json(&lnx, "ceiling").is_none());
    assert!(slot_json(&lnx, "floor").is_none());
    assert_eq!(slot_json(&lnx, ".cue").unwrap()["seq"], 41);

    // 自分の初回 Set のエコーで VisionDirective が誤発火していないこと
    tokio::time::sleep(Duration::from_millis(80)).await;
    while let Ok(ev) = ev_rx.try_recv() {
        assert!(
            !matches!(ev, FieldUiNotification::VisionDirective(_)),
            "own initial vision Set must not trigger self VisionDirective: {ev:?}"
        );
    }

    // 古い .cue では発火せず、まだ音楽信号なし
    assert_eq!(bridge.sample_resonance(now_us(boot)).cue_kind, None);
    assert!(!bridge.has_musical_signal());

    // 2. Ladyland が 4 パートステム (sound.{guitar,bass,drums,kbd}) + .pulse + .cue (seq=42, kind="build") を送出
    for (slot, lvl, pk, name) in [
        (SOUND_GUITAR_SLOT, 0.70, 0.82, "Dublin"),
        (SOUND_BASS_SLOT, 0.80, 0.88, "Sub Monolith"),
        (SOUND_DRUMS_SLOT, 0.85, 0.96, "909 Bunker"),
        (SOUND_KBD_SLOT, 0.65, 0.75, "Glass Pad"),
    ] {
        ladyland
            .set(
                slot,
                json!({"level": lvl, "peak": pk, "muted": false, "voices": 4, "active": name}),
            )
            .await
            .unwrap();
    }
    ladyland
        .set(
            ".pulse",
            json!({"bpm": 124.0, "playing": true, "story_beat": 16.0}),
        )
        .await
        .unwrap();
    ladyland
        .set(
            ".cue",
            json!({"seq": 42, "kind": "build", "label": "ladyland"}),
        )
        .await
        .unwrap();

    eventually(
        Duration::from_secs(3),
        || {
            let r = bridge.sample_resonance(now_us(boot));
            r.pulse_bpm == Some(124.0)
                && (r.energy_peak - 0.96).abs() < 1e-9
                && r.energy_rms > 0.70
                && r.cue_kind.as_deref() == Some("build")
        },
        "4-stem Sound + Pulse + build Cue reflected in DarkNight",
    )
    .await;
    assert!(bridge.has_musical_signal());

    // 3. Lnx Create から Drums を Mute -> DarkNight の peak が 0.96 から 0.88 (Bass) へ即追従
    lnx.set(
        SOUND_DRUMS_SLOT,
        json!({"level": 0.85, "peak": 0.96, "muted": true, "voices": 4, "active": "909 Bunker"}),
    )
    .await
    .unwrap();
    eventually(
        Duration::from_secs(2),
        || (bridge.sample_resonance(now_us(boot)).energy_peak - 0.88).abs() < 1e-9,
        "Drums mute reflected in DarkNight peak",
    )
    .await;

    // 4. Lnx Create から vision.camera ("stage") と vision.light (ceiling=2.2, floor=0.5) を Set
    //    -> DarkNight が VisionDirective を受け取り追従し、エコーループを起こさない (rev が増えない)
    let cam_update = lnx
        .set(VISION_CAMERA_SLOT, json!({"rig": "stage"}))
        .await
        .unwrap();
    let dir1 = wait_for_vision_directive(&mut ev_rx, Duration::from_secs(2)).await;
    assert_eq!(dir1, FieldVisionDirective::CameraRig("stage".into()));
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &dir1,
        now_us(boot)
    ));
    assert_eq!(surface.active_camera_index, 2);
    bridge.publish_surface(&surface);

    let light_update = lnx
        .set(
            VISION_LIGHT_SLOT,
            json!({"ceiling": 2.2, "floor": 0.5, "blackout": false, "released": false}),
        )
        .await
        .unwrap();
    let dir2 = wait_for_vision_directive(&mut ev_rx, Duration::from_secs(2)).await;
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &dir2,
        now_us(boot)
    ));
    bridge.publish_surface(&surface);

    // 120ms 待ってもエコー再送が起きず、club-field Origin の rev が Lnx の Set 時点のまま維持されること
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert_eq!(lnx.get(VISION_CAMERA_SLOT).unwrap().rev, cam_update.rev);
    assert_eq!(lnx.get(VISION_LIGHT_SLOT).unwrap().rev, light_update.rev);

    // 5. DarkNight 側で Camera2 ("crowd") + Blackout + SendCue を操作
    //    -> vision.camera="crowd", vision.light(blackout=true), .cue(seq=43 > 42!) が送出される
    let t = now_us(boot);
    apply_live_key_command(&mut surface, LiveKeyCommand::Camera2, t);
    apply_live_key_command(&mut surface, LiveKeyCommand::ToggleBlackout, t);
    apply_live_key_command(&mut surface, LiveKeyCommand::SendCue, t);
    bridge.publish_surface(&surface);

    eventually(
        Duration::from_secs(3),
        || {
            slot_json(&lnx, VISION_CAMERA_SLOT).is_some_and(|v| v["rig"] == "crowd")
                && slot_json(&lnx, VISION_LIGHT_SLOT)
                    .is_some_and(|v| v["blackout"] == true && v["released"] == false)
                && slot_json(&lnx, ".cue")
                    .is_some_and(|v| v["label"] == "dark-night" && v["seq"] == 43)
        },
        "DarkNight vision.camera / vision.light / monotonic .cue reach Lnx & Ladyland",
    )
    .await;

    // 6. 450ms 以内のクリーン退室
    let drop_start = Instant::now();
    drop(bridge);
    assert!(drop_start.elapsed() < Duration::from_millis(450));
    eventually(
        Duration::from_secs(2),
        || {
            // 非同期外から field.status は呼べないので block_in_place せず下で検証
            true
        },
        "noop",
    )
    .await;
    let start = Instant::now();
    while field.status().await.unwrap().visitors != 2 {
        assert!(start.elapsed() < Duration::from_secs(3));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    ladyland.leave().await;
    lnx.leave().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn req_fld_003_reconnects_quietly_when_fieldd_appears_later_and_after_restart() {
    let probe = std::net::UdpSocket::bind("[::1]:0").unwrap();
    let addr = probe.local_addr().unwrap();
    drop(probe);

    let boot = Instant::now();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let bridge = spawn_club_field_bridge_with_retry(
        addr,
        ClubFieldTarget::default_hq(),
        bunker(),
        ControlSurfaceState::new(),
        boot,
        move |ev| {
            let _ = ev_tx.send(ev);
        },
        Duration::from_millis(100),
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(!bridge.is_connected());

    let (field, server) = start_field(&addr.to_string()).await;
    wait_for(
        &mut ev_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    assert!(bridge.is_connected());
    assert!(!bridge.has_musical_signal());

    field.stop().await;
    server.shutdown().await;
    wait_for(
        &mut ev_rx,
        FieldUiNotification::Disconnected,
        Duration::from_secs(5),
    )
    .await;
    assert!(!bridge.is_connected());

    let (_field2, server2) = restart_field_on(addr).await;
    wait_for(
        &mut ev_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    assert!(bridge.is_connected());

    let drop_start = Instant::now();
    drop(bridge);
    assert!(drop_start.elapsed() < Duration::from_millis(450));
    server2.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn req_fld_003_snapshot_partial_override_inherits_camera_without_reset_and_publishes_local_light_override()
 {
    let (_field, server) = start_field("[::1]:0").await;
    let addr = server.local_addr();
    let bp = bunker();

    let lnx = FieldSlave::join(addr, &hq_key())
        .await
        .expect("mock Lnx Create join");
    let cam_init = lnx
        .set(VISION_CAMERA_SLOT, json!({"rig": "stage"}))
        .await
        .unwrap();
    let light_init = lnx
        .set(
            VISION_LIGHT_SLOT,
            json!({"ceiling": 1.2, "floor": 0.2, "blackout": false, "released": false}),
        )
        .await
        .unwrap();
    assert_eq!(cam_init.rev, 1);
    assert_eq!(light_init.rev, 1);

    // DarkNight がカメラは未 override (wide=0) のまま、照明ノブ (K1=1.0 -> ceiling=4.75) だけ
    // ローカル override を持って入場する（DarkNight.app の autoplay / --main-intensity 相当）
    let mut surface = ControlSurfaceState::new();
    surface.turn_knob(night_core::Lpd8Knob::CeilingIntensity, 1.0);

    let boot = Instant::now();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let bridge = spawn_club_field_bridge(
        addr,
        ClubFieldTarget::default_hq(),
        bp.clone(),
        surface.clone(),
        boot,
        move |ev| {
            let _ = ev_tx.send(ev);
        },
    );

    wait_for(
        &mut ev_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    let dir = wait_for_vision_directive(&mut ev_rx, Duration::from_secs(3)).await;
    assert_eq!(dir, FieldVisionDirective::CameraRig("stage".to_string()));
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &dir,
        now_us(boot)
    ));
    bridge.publish_surface(&surface);

    // ローカル override 側の vision.light (ceiling=4.75) が確実に Set され、
    // 引き継いだ vision.camera (rig="stage") は再 Set されず rev=1 のまま保たれること
    eventually(
        Duration::from_secs(3),
        || {
            slot_json(&lnx, VISION_LIGHT_SLOT)
                .and_then(|v| v["ceiling"].as_f64())
                .is_some_and(|c| (c - 4.75).abs() < 0.02)
        },
        "local lighting override published to vision.light on partial-override join",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(lnx.get(VISION_CAMERA_SLOT).unwrap().rev, 1);
    assert_eq!(
        slot_json(&lnx, VISION_CAMERA_SLOT).unwrap()["rig"],
        json!("stage")
    );
    assert_eq!(lnx.get(VISION_LIGHT_SLOT).unwrap().rev, 2);

    drop(bridge);
    lnx.leave().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn req_fld_003_snapshot_with_only_camera_does_not_reset_camera_while_seeding_missing_light() {
    let (_field, server) = start_field("[::1]:0").await;
    let addr = server.local_addr();
    let bp = bunker();

    let lnx = FieldSlave::join(addr, &hq_key())
        .await
        .expect("mock Lnx Create join");
    let cam_init = lnx
        .set(VISION_CAMERA_SLOT, json!({"rig": "orbit"}))
        .await
        .unwrap();
    assert_eq!(cam_init.rev, 1);

    let mut surface = ControlSurfaceState::new();
    let boot = Instant::now();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let bridge = spawn_club_field_bridge(
        addr,
        ClubFieldTarget::default_hq(),
        bp.clone(),
        surface.clone(),
        boot,
        move |ev| {
            let _ = ev_tx.send(ev);
        },
    );

    wait_for(
        &mut ev_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    let dir = wait_for_vision_directive(&mut ev_rx, Duration::from_secs(3)).await;
    assert_eq!(dir, FieldVisionDirective::CameraRig("orbit".to_string()));
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &dir,
        now_us(boot)
    ));
    bridge.publish_surface(&surface);

    eventually(
        Duration::from_secs(3),
        || slot_json(&lnx, VISION_LIGHT_SLOT).is_some(),
        "missing vision.light seeded on join",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(lnx.get(VISION_CAMERA_SLOT).unwrap().rev, 1);
    assert_eq!(
        slot_json(&lnx, VISION_CAMERA_SLOT).unwrap()["rig"],
        json!("orbit")
    );
    assert_eq!(lnx.get(VISION_LIGHT_SLOT).unwrap().rev, 1);

    drop(bridge);
    lnx.leave().await;
    server.shutdown().await;
}

/// `presence.List` を持つ本物の `club_field::protocol::FieldServer`（`~studio` と `@anycreative~shared` を同時ホスト）で
/// 明示ターゲット未指定 (`pinned_target = None`) のときに手元 `~studio` を自動選択して Join・HUD 動的更新し、
/// `List` 未対応の模擬旧サーバでは `~hq` にフォールバックすること、さらに `join_token` が `JoinRequest` で運ばれることを実 QUIC で検証する。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn req_fld_001_auto_discovers_local_tilde_field_falls_back_to_hq_and_forwards_join_token() {
    use club_field::protocol::{
        FEED, FIELD_KDL, JOIN, JoinReply, JoinRequest, NAMESPACE, PRESENCE, PROTOCOL_NAME, SET,
        SetReply,
    };

    struct TestVisit(club_field::runtime::Presence);
    impl unison::sync::FeedSource for TestVisit {
        async fn next(&mut self) -> Option<Vec<unison::sync::SlotUpdate>> {
            self.0.next().await
        }
    }

    // 1. 本物の FieldServer (`@anycreative~shared` と手元 `~studio` をホスト):
    //    `pinned_target = None` で `~hq` ハードコードではなく `presence.List` から手元 `~studio` を自動検出すること
    let real_host = Arc::new(Host::new());
    let _shared = real_host
        .create(FieldKey::new("anycreative", "shared"), Place::Local, 1)
        .expect("create @anycreative~shared");
    let _local_studio = real_host
        .create(FieldKey::new("", "studio"), Place::Local, 1)
        .expect("create ~studio");
    let real_server = FieldServer::start(real_host, "[::1]:0")
        .await
        .expect("start real FieldServer");
    let real_addr = real_server.local_addr();
    let bp = bunker();

    let (real_tx, mut real_rx) = mpsc::unbounded_channel();
    let boot = Instant::now();
    let real_bridge = spawn_club_field_bridge_auto_with_retry(
        real_addr,
        None,
        bp.clone(),
        ControlSurfaceState::new(),
        boot,
        move |ev| {
            let _ = real_tx.send(ev);
        },
        Duration::from_millis(80),
    );
    wait_for(
        &mut real_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(real_bridge.target_canonical(), "~studio");

    let ladyland_studio = FieldSlave::join(real_addr, &FieldKey::new("", "studio"))
        .await
        .expect("Ladyland joins ~studio");
    ladyland_studio
        .set(
            SOUND_GUITAR_SLOT,
            json!({"level": 0.75, "peak": 0.9, "muted": false, "voices": 3, "active": "StudioLead"}),
        )
        .await
        .unwrap();
    eventually(
        Duration::from_secs(3),
        || real_bridge.sample_resonance(now_us(boot)).energy_rms > 0.4,
        "DarkNight receives sound.guitar from auto-discovered ~studio",
    )
    .await;
    eventually(
        Duration::from_secs(3),
        || slot_json(&ladyland_studio, VISION_CAMERA_SLOT).is_some(),
        "~studio has DarkNight vision.camera",
    )
    .await;

    drop(real_bridge);
    ladyland_studio.leave().await;
    real_server.shutdown().await;

    // 2. List 未対応サーバ (unknown_request) かつ join_token 検証サーバ:
    //    List 失敗時に ~hq へフォールバックし、設定された join_token を JoinRequest に載せて入場できること
    let host = Arc::new(Host::new());
    let _hq = host
        .create(FieldKey::new("", "hq"), Place::Local, 1)
        .expect("create ~hq");
    let observed_tokens = Arc::new(std::sync::Mutex::new(Vec::<Option<String>>::new()));

    let server = unison::ProtocolServer::with_identity(PROTOCOL_NAME, "0.2.0", NAMESPACE);
    server.enable_discovery(FIELD_KDL).await.unwrap();
    let host_for_srv = Arc::clone(&host);
    let tokens_for_srv = Arc::clone(&observed_tokens);
    server
        .register_channel(PRESENCE, move |ctx, stream| {
            let host = Arc::clone(&host_for_srv);
            let tokens = Arc::clone(&tokens_for_srv);
            async move {
                let channel = Arc::new(unison::network::UnisonChannel::new(stream));
                let mut joined_field: Option<(FieldHandle, tokio::task::JoinHandle<()>)> = None;
                loop {
                    let msg = match channel.recv().await {
                        Ok(m) if m.msg_type == unison::network::MessageType::Request => m,
                        Ok(_) => continue,
                        Err(e) if e.is_normal_close() => break,
                        Err(e) => return Err(e),
                    };
                    let res = match msg.method.as_str() {
                        JOIN => {
                            let req: JoinRequest =
                                serde_json::from_value(msg.payload_as_value().unwrap()).unwrap();
                            tokens.lock().unwrap().push(req.join_token.clone());
                            if req.join_token.as_deref() != Some("performer-jwt-token") {
                                channel
                                    .send_response(
                                        msg.id,
                                        &msg.method,
                                        &JoinReply::Refused {
                                            error: "unauthorized".into(),
                                        },
                                    )
                                    .await
                            } else {
                                let key = FieldKey::new(req.owner, req.name);
                                match host.find(&key) {
                                    Some(club_field::host::Hosted::Field(fh)) => {
                                        let (snap, presence) = fh.join().await.unwrap();
                                        let feed = ctx.open_server_stream(FEED).await.unwrap();
                                        let fwd = unison::sync::spawn_feed(
                                            TestVisit(presence),
                                            feed,
                                            Arc::clone(&channel),
                                        );
                                        joined_field = Some((fh, fwd));
                                        channel
                                            .send_response(
                                                msg.id,
                                                &msg.method,
                                                &JoinReply::Joined(snap),
                                            )
                                            .await
                                    }
                                    _ => {
                                        channel
                                            .send_response(
                                                msg.id,
                                                &msg.method,
                                                &JoinReply::Refused {
                                                    error: "no_such_field".into(),
                                                },
                                            )
                                            .await
                                    }
                                }
                            }
                        }
                        SET => {
                            let reply = if let Some((fh, _)) = &joined_field {
                                let parsed = unison::sync::parse_set_request(&msg).unwrap();
                                match fh.set_bytes(parsed.slot, parsed.payload).await {
                                    Ok(u) => unison::sync::into_set_reply(Ok(u)),
                                    Err(_) => SetReply::Refused {
                                        error: "stopped".into(),
                                    },
                                }
                            } else {
                                SetReply::Refused {
                                    error: "not_joined".into(),
                                }
                            };
                            channel.send_response(msg.id, &msg.method, &reply).await
                        }
                        _ => {
                            channel
                                .send_error(
                                    msg.id,
                                    &msg.method,
                                    &json!({"error": "unknown_request"}),
                                )
                                .await
                        }
                    };
                    if let Err(e) = res {
                        if let Some((_, fwd)) = joined_field.take() {
                            fwd.abort();
                        }
                        return Err(e);
                    }
                }
                if let Some((_, fwd)) = joined_field.take() {
                    fwd.abort();
                }
                Ok(())
            }
        })
        .await;
    let srv_handle = Arc::new(server).listener("[::1]:0").spawn().await.unwrap();
    let auth_addr = srv_handle.local_addr();

    let cfg = ClubFieldBridgeConfig {
        enabled: true,
        addr: auth_addr,
        pinned_target: None,
        target: ClubFieldTarget::default_hq(),
        join_token: Some("performer-jwt-token".to_string()),
    };
    let (auth_tx, mut auth_rx) = mpsc::unbounded_channel();
    let auth_bridge = spawn_club_field_bridge_from_config_with_retry(
        &cfg,
        bp,
        ControlSurfaceState::new(),
        Instant::now(),
        move |ev| {
            let _ = auth_tx.send(ev);
        },
        Duration::from_millis(80),
    );
    wait_for(
        &mut auth_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    assert_eq!(auth_bridge.target_canonical(), "~hq");
    assert_eq!(
        *observed_tokens.lock().unwrap(),
        vec![Some("performer-jwt-token".to_string())]
    );

    drop(auth_bridge);
    let _ = srv_handle.shutdown().await;
}
