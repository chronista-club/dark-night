// Action: mem_1CheEjktMSxYknKkXdCde6
// Spec: docs/spec/03-lnx-lpd8-bridge.md (REQ-M2A-003)

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use dark_night::lnx_bridge::{
    DARK_NIGHT_CLIENT_ID, Lpd8SessionDirective, build_initial_lease_sysex_burst,
    is_authorized_lnx_port, plan_lpd8_directive, spawn_lnx_lpd8_bridge,
};
use lnx_client::protocol::{
    Assignment, GearState, Lease, Phase,
    wire::{GearView, NativePorts, ServiceInfo, Snapshot},
};
use night_core::Rgb8;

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
