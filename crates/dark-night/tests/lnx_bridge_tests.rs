// Action: mem_1CheEjktMSxYknKkXdCde6, mem_1ChjKXzbsZ1NnAaL8aZgZd
// Spec: docs/spec/03-lnx-lpd8-bridge.md (REQ-M2A-003), docs/spec/09-app-store-testflight.md (REQ-MAS-003)

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use dark_night::lnx_bridge::{
    DARK_NIGHT_CLIENT_ID, DARK_NIGHT_DISPLAY_NAME, Lpd8SessionDirective, MINILAB_GEAR_ID,
    build_initial_lease_sysex_burst, build_minilab_initial_lease_sysex_burst,
    connect_lnx_from_paths, is_authorized_lnx_port, plan_gear_directive, plan_lpd8_directive,
    resolve_lnx_endpoint_candidates, spawn_lnx_lpd8_bridge,
};
use lnx_client::protocol::{
    Assignment, GearState, Lease, PROTOCOL_VERSION, Phase,
    wire::{CHANNEL, Endpoint, GearView, Hello, NativePorts, Reply, ServiceInfo, Snapshot},
};
use night_core::Rgb8;
use unison::network::{
    InternalMeshKeypair, MessageType, ProtocolServer, TrustAnchors, UnisonChannel,
};

fn make_snapshot(session_id: &str, lpd8_view: GearView) -> Snapshot {
    Snapshot {
        sequence: 1,
        protocol_version: 1,
        server_epoch: "epoch-1".to_string(),
        session_id: session_id.to_string(),
        gears: vec![lpd8_view],
        service: ServiceInfo::default(),
    }
}

fn base_lpd8_view() -> GearView {
    GearView {
        state: GearState {
            gear_id: "lpd8".to_string(),
            profile_id: "lpd8".to_string(),
            name: "LPD8 mk2".to_string(),
            present: true,
            assignment: Assignment {
                client_id: None,
                revision: 6,
                expected: true,
            },
            phase: Phase::Off,
            lease: None,
            releasing_to: None,
        },
        controls: vec![],
        native_ports: NativePorts::default(),
        error: None,
        configuring: false,
        current_setup: None,
        setup_owners: BTreeMap::new(),
        config_error: None,
    }
}

#[test]
fn req_m2a_003_rejects_raw_physical_ports_other_apps_and_stale_leases() {
    let token = "boot-a:7";
    assert!(is_authorized_lnx_port(
        "Lnx/dark-night/boot-a:7/1097563378 | LPD8 mk2",
        DARK_NIGHT_CLIENT_ID,
        token
    ));

    // Raw physical CoreMIDI port MUST NEVER be opened
    assert!(!is_authorized_lnx_port(
        "LPD8 mk2",
        DARK_NIGHT_CLIENT_ID,
        token
    ));
    // Other app bridges MUST NEVER be opened
    assert!(!is_authorized_lnx_port(
        "Lnx/vp/boot-a:7/1097563378 | LPD8 mk2",
        DARK_NIGHT_CLIENT_ID,
        token
    ));
    assert!(!is_authorized_lnx_port(
        "Lnx/ladyland/boot-a:7/1097563378 | LPD8 mk2",
        DARK_NIGHT_CLIENT_ID,
        token
    ));
    // Stale lease token MUST NEVER be opened
    assert!(!is_authorized_lnx_port(
        "Lnx/dark-night/boot-a:6/1097563378 | LPD8 mk2",
        DARK_NIGHT_CLIENT_ID,
        token
    ));
}

#[test]
fn req_m2a_003_plans_polite_enable_active_filtering_and_quiesce_handoff() {
    // 1. Present & unassigned -> polite RequestEnable once
    let unassigned = make_snapshot("ses-dn", base_lpd8_view());
    assert_eq!(
        plan_lpd8_directive(&unassigned, false),
        Lpd8SessionDirective::RequestEnable {
            expected_revision: 6
        }
    );
    assert_eq!(
        plan_lpd8_directive(&unassigned, true),
        Lpd8SessionDirective::Idle,
        "after initial auto-enable attempt, respect user turning it Off in lnx creare"
    );

    // 2. Owned by another app (e.g. ladyland) -> never steal
    let mut owned_by_other = base_lpd8_view();
    owned_by_other.state.assignment.client_id = Some("ladyland".to_string());
    owned_by_other.state.phase = Phase::Active;
    assert_eq!(
        plan_lpd8_directive(&make_snapshot("ses-dn", owned_by_other), false),
        Lpd8SessionDirective::Idle
    );

    // 3. Active lease for our session -> filters ports strictly through is_authorized_lnx_port
    let mut active = base_lpd8_view();
    active.state.assignment.client_id = Some("dark-night".to_string());
    active.state.phase = Phase::Active;
    active.state.lease = Some(Lease {
        session_id: "ses-dn".to_string(),
        token: "epoch:9".to_string(),
    });
    active.native_ports = NativePorts {
        inputs: vec![
            "LPD8 mk2".to_string(), // bogus raw port filtered out
            "Lnx/dark-night/epoch:9/111 | LPD8 mk2".to_string(),
        ],
        outputs: vec!["Lnx/dark-night/epoch:9/222 | LPD8 mk2".to_string()],
    };
    assert_eq!(
        plan_lpd8_directive(&make_snapshot("ses-dn", active), true),
        Lpd8SessionDirective::ActiveLease {
            lease_token: "epoch:9".to_string(),
            authorized_inputs: vec!["Lnx/dark-night/epoch:9/111 | LPD8 mk2".to_string()],
            authorized_output: Some("Lnx/dark-night/epoch:9/222 | LPD8 mk2".to_string()),
        }
    );

    // 4. Releasing phase for our session -> immediate Quiesce
    let mut releasing = base_lpd8_view();
    releasing.state.phase = Phase::Releasing;
    releasing.state.lease = Some(Lease {
        session_id: "ses-dn".to_string(),
        token: "epoch:9".to_string(),
    });
    assert_eq!(
        plan_lpd8_directive(&make_snapshot("ses-dn", releasing), true),
        Lpd8SessionDirective::Quiesce {
            lease_token: "epoch:9".to_string()
        }
    );
}

#[test]
fn req_m2a_002_paces_initial_led_and_program_get_burst_and_shuts_down_promptly() {
    let mut colors = [Rgb8::OFF; 8];
    colors[0] = Rgb8::new(235, 245, 255);
    let burst = build_initial_lease_sysex_burst(&colors);

    // 1 initial 56B LED frame first (instant visual feedback) + 4 Program GET (9B) frames, each paced >= 45ms
    assert_eq!(burst.len(), 5);
    assert_eq!(burst[0].0.len(), 56);
    assert_eq!(
        &burst[0].0[0..7],
        &[0xF0, 0x47, 0x7F, 0x4C, 0x06, 0x00, 0x30]
    );
    for (idx, (bytes, delay_after)) in burst.iter().enumerate() {
        if idx > 0 {
            assert_eq!(bytes.len(), 9);
            assert_eq!(bytes[4], 0x03);
            assert_eq!(bytes[7], idx as u8);
        }
        assert!(
            *delay_after >= Duration::from_millis(45),
            "every initial SysEx frame must pace LPD8 mk2 hardware window"
        );
    }

    // Immediate drop after spawning bridge must cancel cleanly without stalling the UI thread
    let started = Instant::now();
    let handle = spawn_lnx_lpd8_bridge(colors, |_| {});
    drop(handle);
    assert!(
        started.elapsed() < Duration::from_millis(450),
        "bridge drop must be bounded (<450ms), took {:?}",
        started.elapsed()
    );
}

#[test]
fn req_mas_003_resolves_lnx_endpoint_candidates_across_env_app_group_and_sandbox_home() {
    let sandbox_home = Path::new("/Users/mako/Library/Containers/tech.anycreative.darknight/Data");
    let candidates = resolve_lnx_endpoint_candidates(
        Some(Path::new("/tmp/custom-lnx-endpoint.json")),
        Some(sandbox_home),
    );

    assert_eq!(
        candidates,
        vec![
            Path::new("/tmp/custom-lnx-endpoint.json").to_path_buf(),
            Path::new(
                "/Users/mako/Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/endpoint.json"
            )
            .to_path_buf(),
            Path::new(
                "/Users/mako/Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/server/endpoint.json"
            )
            .to_path_buf(),
            sandbox_home
                .join("Library/Application Support/tech.anycreative.lnx-server/endpoint.json"),
        ]
    );

    // Non-sandboxed normal $HOME also resolves Group Containers before Application Support
    let normal_home = Path::new("/Users/mako");
    let normal_candidates = resolve_lnx_endpoint_candidates(None, Some(normal_home));
    assert_eq!(
        normal_candidates,
        vec![
            Path::new(
                "/Users/mako/Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/endpoint.json"
            )
            .to_path_buf(),
            Path::new(
                "/Users/mako/Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/server/endpoint.json"
            )
            .to_path_buf(),
            Path::new(
                "/Users/mako/Library/Application Support/tech.anycreative.lnx-server/endpoint.json"
            )
            .to_path_buf(),
        ]
    );
}

#[tokio::test]
async fn req_mas_003_falls_through_stale_endpoint_json_to_live_lnx_candidate() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("dark_night_lnx_fallthrough_{nanos}"));
    std::fs::create_dir_all(&tmp).expect("mkdir tmp");

    let pair =
        InternalMeshKeypair::generate(["localhost".into(), "::1".into(), "127.0.0.1".into()])
            .expect("generate mesh keypair");
    let TrustAnchors::Custom(certs) = pair.client_trust_anchors else {
        panic!("expected custom trust anchors");
    };

    let server = Arc::new(ProtocolServer::with_identity(
        "lnx-gear",
        "1.0.0",
        "club.chronista.lnx",
    ));
    server
        .register_channel(CHANNEL, move |_ctx, stream| async move {
            let channel = UnisonChannel::new(stream);
            let msg = channel.recv().await?;
            if msg.msg_type == MessageType::Request && msg.method == "Hello" {
                let snap = Snapshot {
                    sequence: 1,
                    protocol_version: PROTOCOL_VERSION,
                    server_epoch: "epoch-live-fallback".to_string(),
                    session_id: "sess-1".to_string(),
                    gears: vec![],
                    service: ServiceInfo::default(),
                };
                let reply = Reply {
                    snapshot: Some(snap),
                    error: None,
                };
                channel.send_response(msg.id, &msg.method, &reply).await?;
            }
            Ok(())
        })
        .await;

    // Bind both [::1] and 127.0.0.1 on the same ephemeral port so `localhost` resolves cleanly
    let mut handles = None;
    for _ in 0..8 {
        let h6 = server
            .clone()
            .listener("[::1]:0")
            .cert(pair.server_cert_source.clone())
            .spawn()
            .await
            .expect("bind v6");
        let port = h6.local_addr().port();
        if let Ok(h4) = server
            .clone()
            .listener(&format!("127.0.0.1:{port}"))
            .cert(pair.server_cert_source.clone())
            .spawn()
            .await
        {
            handles = Some((port, h6, h4));
            break;
        }
        let _ = h6.shutdown().await;
    }
    let (live_port, h6, h4) = handles.expect("bound loopback pair");

    // Candidate 1: readable JSON on disk, but stale/unreachable endpoint
    let stale_path: PathBuf = tmp.join("stale_group_endpoint.json");
    let stale_ep = Endpoint {
        protocol_version: 999,
        port: 1,
        server_epoch: "epoch-dead".to_string(),
        certificate_der: certs[0].as_ref().to_vec(),
        auth_token: "stale-token".to_string(),
        pid: None,
    };
    std::fs::write(&stale_path, serde_json::to_vec(&stale_ep).unwrap()).expect("write stale");

    // Candidate 2: live lnx-server endpoint
    let live_path: PathBuf = tmp.join("live_app_support_endpoint.json");
    let live_ep = Endpoint {
        protocol_version: PROTOCOL_VERSION,
        port: live_port,
        server_epoch: "epoch-live-fallback".to_string(),
        certificate_der: certs[0].as_ref().to_vec(),
        auth_token: "live-token".to_string(),
        pid: None,
    };
    std::fs::write(&live_path, serde_json::to_vec(&live_ep).unwrap()).expect("write live");

    let hello = Hello {
        protocol_version: PROTOCOL_VERSION,
        client_id: DARK_NIGHT_CLIENT_ID.to_string(),
        display_name: DARK_NIGHT_DISPLAY_NAME.to_string(),
        auth_token: String::new(),
        native_midi: true,
        initial_enabled_profiles: vec![],
    };

    let (client, snap) = connect_lnx_from_paths(&[stale_path, live_path], hello)
        .await
        .expect("must fall through stale candidate #1 and connect to live candidate #2");
    assert_eq!(snap.server_epoch, "epoch-live-fallback");

    let _ = client.close().await;
    let _ = h6.shutdown().await;
    let _ = h4.shutdown().await;
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn req_mlab_001_plans_minilab_lease_and_builds_non_destructive_working_memory_burst() {
    let mut minilab = base_lpd8_view();
    minilab.state.gear_id = MINILAB_GEAR_ID.to_string();
    minilab.state.profile_id = MINILAB_GEAR_ID.to_string();
    minilab.state.name = "Arturia MiniLab mkII".to_string();
    minilab.state.assignment.client_id = Some("dark-night".to_string());
    minilab.state.phase = Phase::Active;
    minilab.state.lease = Some(Lease {
        session_id: "ses-dn".to_string(),
        token: "epoch:21".to_string(),
    });
    minilab.native_ports = NativePorts {
        inputs: vec![
            "Arturia MiniLab mkII".to_string(),
            "Lnx/dark-night/epoch:21/3589898850 | Arturia MiniLab mkII".to_string(),
        ],
        outputs: vec!["Lnx/dark-night/epoch:21/663654761 | Arturia MiniLab mkII".to_string()],
    };

    let snap = make_snapshot("ses-dn", minilab);
    assert_eq!(
        plan_gear_directive(&snap, MINILAB_GEAR_ID, true),
        Lpd8SessionDirective::ActiveLease {
            lease_token: "epoch:21".to_string(),
            authorized_inputs: vec![
                "Lnx/dark-night/epoch:21/3589898850 | Arturia MiniLab mkII".to_string()
            ],
            authorized_output: Some(
                "Lnx/dark-night/epoch:21/663654761 | Arturia MiniLab mkII".to_string()
            ),
        }
    );

    let mut vm = night_core::MiniLabVm::new();
    let mut leds = [Rgb8::OFF; 16];
    leds[0] = Rgb8::new(235, 245, 255);
    leds[8] = Rgb8::new(20, 220, 80);
    let burst = build_minilab_initial_lease_sysex_burst(&mut vm, &leds);
    // 16 initial Pad LED frames (cmd = 0x02, param = 0x10) + read-only Working Memory GET frames (cmd = 0x01)
    assert!(burst.len() > 16);
    for (idx, (bytes, _)) in burst.iter().enumerate() {
        assert_eq!(bytes[0], 0xF0);
        assert_eq!(*bytes.last().unwrap(), 0xF7);
        if idx < 16 {
            assert_eq!(bytes[6], 0x02);
            assert_eq!(bytes[8], 0x10);
        } else {
            assert_eq!(bytes[6], 0x01, "Working Memory probe must be read-only GET");
        }
    }
}
