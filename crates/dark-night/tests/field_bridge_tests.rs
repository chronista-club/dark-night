// Action: mem_1Ci8fp9GP8m7ArbhDKgPJd (Epic: mem_1Ci8fi2Qxccmv5pxCt61hn)
// Spec: docs/spec/11-club-field-resonance.md (REQ-FLD-001, REQ-FLD-003)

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
    resolve_field_config, spawn_club_field_bridge, spawn_club_field_bridge_with_retry,
};
use dark_night::{LiveKeyCommand, apply_live_key_command};
use night_core::{ClubFieldTarget, ControlSurfaceState, Lpd8Knob, SpaceBlueprint, TimeUs};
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
fn req_fld_001_config_defaults_to_studio_on_ipv6_loopback() {
    let r = resolve_field_config(None, None, false, &env_of(&[]));
    assert!(r.warnings.is_empty());
    assert_eq!(
        r.config,
        ClubFieldBridgeConfig {
            enabled: true,
            addr: DEFAULT_FIELD_ADDR.parse().unwrap(),
            target: ClubFieldTarget::default_studio(),
        }
    );
    assert_eq!(r.config.addr, "[::1]:7879".parse::<SocketAddr>().unwrap());
}

#[test]
fn req_fld_001_config_prefers_cli_over_env_over_default() {
    let env = env_of(&[
        ("DARK_NIGHT_FIELD_ADDR", "[::1]:9000"),
        ("DARK_NIGHT_FIELD_TARGET", "@anycreative#anycreative-hq"),
    ]);
    let from_env = resolve_field_config(None, None, false, &env);
    assert_eq!(from_env.config.addr, "[::1]:9000".parse().unwrap());
    assert_eq!(
        from_env.config.target.canonical(),
        "@anycreative#anycreative-hq"
    );
    assert!(from_env.warnings.is_empty());

    let from_cli = resolve_field_config(
        Some(ClubFieldTarget::parse("#live").unwrap()),
        Some("127.0.0.1:7999".parse().unwrap()),
        false,
        &env,
    );
    assert_eq!(from_cli.config.addr, "127.0.0.1:7999".parse().unwrap());
    assert_eq!(from_cli.config.target.canonical(), "#live");
    assert!(from_cli.config.enabled);
}

#[test]
fn req_fld_001_invalid_env_values_warn_and_fall_back_to_defaults() {
    let env = env_of(&[
        ("DARK_NIGHT_FIELD_ADDR", "not-an-addr"),
        ("DARK_NIGHT_FIELD_TARGET", "@local"),
    ]);
    let r = resolve_field_config(None, None, false, &env);
    assert_eq!(r.config.addr, DEFAULT_FIELD_ADDR.parse().unwrap());
    assert_eq!(r.config.target, ClubFieldTarget::default_studio());
    assert_eq!(r.warnings.len(), 2, "{:?}", r.warnings);
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("DARK_NIGHT_FIELD_ADDR"))
    );
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("DARK_NIGHT_FIELD_TARGET"))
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
    let handle = FieldBridgeHandle::disabled(
        ControlSurfaceState::new(),
        ClubFieldTarget::default_studio(),
    );
    assert!(!handle.is_connected());
    assert!(!handle.has_musical_signal());
    assert_eq!(handle.target_canonical(), "#studio");
    handle.publish_surface(&ControlSurfaceState::new());
    let r = handle.sample_resonance(TimeUs(1_234));
    assert_eq!(r.playhead_time_us, TimeUs(1_234));
    assert_eq!(r.energy_rms, 0.0);
    let start = Instant::now();
    drop(handle);
    assert!(start.elapsed() < Duration::from_millis(50));
}

// ───────────────────── REQ-FLD-003: 実 QUIC 双方向同期 ─────────────────────

fn bunker() -> SpaceBlueprint {
    let kdl = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl"),
    )
    .expect("read bunker.kdl");
    SpaceBlueprint::parse_kdl(&kdl).expect("parse bunker.kdl")
}

fn studio_key() -> FieldKey {
    FieldKey::new("", "studio")
}

async fn start_field(listen: &str) -> (FieldHandle, FieldServer) {
    let host = Arc::new(Host::new());
    let field = host
        .create(studio_key(), Place::Local, 1)
        .expect("create #studio");
    let server = FieldServer::start(host, listen)
        .await
        .expect("start FieldServer");
    (field, server)
}

/// 同一プロセス内で同じポートに立て直す（前の endpoint が接続を畳み終えるまで再バインドを待つ）。
/// 実運用の fieldd 再起動はプロセス終了でポートが解放されるので、これはテスト固有の事情。
async fn restart_field_on(addr: SocketAddr) -> (FieldHandle, FieldServer) {
    let start = Instant::now();
    loop {
        let host = Arc::new(Host::new());
        let field = host.create(studio_key(), Place::Local, 1).unwrap();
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
async fn req_fld_003_field_slave_bidirectional_sync_with_mock_ladyland() {
    let (field, server) = start_field("[::1]:0").await;
    let addr = server.local_addr();

    // 入場前に古い .cue（10 分前の名残）が Field に置かれている
    field
        .set(
            ".cue",
            json!({"seq": 41, "kind": "blackout", "label": "ladyland"}),
        )
        .await
        .unwrap();

    // 模擬 Ladyland が同じ #studio に入場
    let mut ladyland = FieldSlave::join(addr, &studio_key())
        .await
        .expect("mock Ladyland join");

    // 入場前のローカル SendCue は送出しない
    let mut surface = ControlSurfaceState::new();
    apply_live_key_command(&mut surface, LiveKeyCommand::SendCue, TimeUs(10_000));
    let boot = Instant::now();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let bridge = spawn_club_field_bridge(
        addr,
        ClubFieldTarget::default_studio(),
        bunker(),
        surface.clone(),
        boot,
        move |ev| {
            let _ = ev_tx.send(ev);
        },
    );
    assert_eq!(bridge.target_canonical(), "#studio");

    wait_for(
        &mut ev_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    assert!(bridge.is_connected());
    assert_eq!(field.status().await.unwrap().visitors, 2);

    // 初期 camera が Field に合流し、古い SendCue は送られていない
    eventually(
        Duration::from_secs(2),
        || slot_json(&ladyland, "camera").is_some(),
        "initial camera slot",
    )
    .await;
    assert_eq!(slot_json(&ladyland, "camera").unwrap()["rig"], "wide");
    assert_eq!(
        slot_json(&ladyland, ".cue").unwrap()["label"],
        "ladyland",
        "pre-join SendCue must not be replayed"
    );

    // 古い .cue では発火しない／空 Field 扱い
    let r0 = bridge.sample_resonance(now_us(boot));
    assert_eq!(r0.cue_kind, None, "stale snapshot .cue must not fire");
    assert!(!bridge.has_musical_signal());

    // 模擬 Ladyland が演奏を始める
    ladyland
        .set(
            "ladyland.tracks",
            json!([
                {"id": 1, "name": "Kick", "color": "#FF8800", "selected": false, "level": 0.7},
                {"id": 2, "name": "Bass", "color": null, "selected": true, "level": 0.84}
            ]),
        )
        .await
        .unwrap();
    ladyland
        .set(
            ".pulse",
            json!({"bpm": 126.0, "playing": true, "story_beat": 32.0}),
        )
        .await
        .unwrap();
    ladyland
        .set(
            ".energy",
            json!({"rms": 0.58, "peak": 0.84, "selected_track": 2,
                   "active_tracks": [{"track": 2, "name": "Bass", "level": 0.84, "color": null}]}),
        )
        .await
        .unwrap();
    ladyland
        .set(
            ".cue",
            json!({"seq": 1, "kind": "drop", "label": "ladyland"}),
        )
        .await
        .unwrap();

    eventually(
        Duration::from_secs(3),
        || {
            let r = bridge.sample_resonance(now_us(boot));
            r.pulse_bpm == Some(126.0)
                && (r.energy_rms - 0.58).abs() < 1e-9
                && (r.energy_peak - 0.84).abs() < 1e-9
                && r.cue_kind.as_deref() == Some("drop")
        },
        "Ladyland slots reflected in sample_resonance",
    )
    .await;
    assert!(bridge.has_musical_signal());
    let t = now_us(boot);
    let r = bridge.sample_resonance(t);
    assert_eq!(r.playhead_time_us, t, "local clock domain");
    // story_beat 32 @ 126 BPM = 15.238s ぶん過去に起点が位相ロックされる
    let beat_span_us = (32.0_f64 * 60_000_000.0 / 126.0).round() as i64;
    let origin_age = t.0 - r.time_origin_us.0;
    assert!(
        origin_age >= beat_span_us && origin_age < beat_span_us + 3_000_000,
        "time_origin_us must be phase-locked to story_beat (age {origin_age}us)"
    );
    let cue_at = r.cue_at_time_us.expect("live cue timestamp");
    assert!(cue_at <= t && t.0 - cue_at.0 < 3_000_000);

    // DarkNight 側の操作: Camera2 + K1 + SendCue
    apply_live_key_command(&mut surface, LiveKeyCommand::Camera2, t);
    apply_live_key_command(&mut surface, LiveKeyCommand::SendCue, t);
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.9);
    bridge.publish_surface(&surface);

    let expected_seq = surface.emitted_cue_count;
    let changed = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let cam = slot_json(&ladyland, "camera");
            if let (Some(ceiling), Some(cue)) = (
                slot_json(&ladyland, "ceiling"),
                slot_json(&ladyland, ".cue"),
            ) && cam.as_ref().is_some_and(|c| c["rig"] == "low-grid")
                && cue["label"] == "dark-night"
            {
                return (ceiling, cue);
            }
            // slave.changed() でも合流を観測できる
            let _ = tokio::time::timeout(Duration::from_millis(50), ladyland.changed()).await;
        }
    })
    .await
    .expect("DarkNight outbound slots reach mock Ladyland");
    let (ceiling, cue) = changed;
    assert!(ceiling["intensity"].as_f64().unwrap() > 1.0);
    assert_eq!(
        cue,
        json!({"seq": expected_seq, "kind": "drop", "label": "dark-night"})
    );

    // 自分の .cue の echo では cue_kind が上書きされない（Ladyland の drop を保持）
    tokio::time::sleep(Duration::from_millis(100)).await;
    let after_echo = bridge.sample_resonance(now_us(boot));
    assert_eq!(after_echo.cue_at_time_us, Some(cue_at));

    // drop は 450ms 以内にクリーン終了し、visitor が退室する
    let drop_start = Instant::now();
    drop(bridge);
    let took = drop_start.elapsed();
    assert!(
        took < Duration::from_millis(450),
        "bridge drop took {took:?}"
    );
    let start = Instant::now();
    loop {
        let visitors = field.status().await.unwrap().visitors;
        if visitors == 1 {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "DarkNight visitor did not leave (visitors={visitors})"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    ladyland.leave().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn req_fld_003_reconnects_quietly_when_fieldd_appears_later_and_after_restart() {
    // 空いているポートを確保してから手放し、fieldd 未起動の状態を作る
    let probe = std::net::UdpSocket::bind("[::1]:0").unwrap();
    let addr = probe.local_addr().unwrap();
    drop(probe);

    let boot = Instant::now();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let bridge = spawn_club_field_bridge_with_retry(
        addr,
        ClubFieldTarget::default_studio(),
        bunker(),
        ControlSurfaceState::new(),
        boot,
        move |ev| {
            let _ = ev_tx.send(ev);
        },
        Duration::from_millis(100),
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!bridge.is_connected());

    // fieldd が後から起動 → 自動接続
    let (field, server) = start_field(&addr.to_string()).await;
    wait_for(
        &mut ev_rx,
        FieldUiNotification::Connected,
        Duration::from_secs(5),
    )
    .await;
    assert!(bridge.is_connected());
    assert!(!bridge.has_musical_signal(), "空の常駐 fieldd は信号なし");

    // fieldd 停止 → Disconnected → 再起動で再接続
    field.stop().await;
    server.shutdown().await;
    wait_for(
        &mut ev_rx,
        FieldUiNotification::Disconnected,
        Duration::from_secs(5),
    )
    .await;
    assert!(!bridge.is_connected());
    let r = bridge.sample_resonance(TimeUs(77));
    assert_eq!(r.playhead_time_us, TimeUs(77));
    assert_eq!(r.pulse_bpm, None);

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
