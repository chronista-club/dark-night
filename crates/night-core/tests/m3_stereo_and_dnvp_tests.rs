// Action: mem_1ChfL19xRwj9Jhkr6B8XEs
// Spec: docs/spec/08-visionos-immersive-space.md (REQ-M3-001, REQ-M3-002)

use std::path::PathBuf;

use night_core::{
    ControlSurfaceState, DnvpPacket, EyeViewPose, Lpd8Knob, Lpd8Pad, ResonanceInput, SceneRigState,
    SpaceBlueprint, TimeUs,
};

fn bunker_blueprint() -> SpaceBlueprint {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl");
    let raw = std::fs::read_to_string(p).expect("read bunker.kdl");
    SpaceBlueprint::parse_kdl(&raw).expect("parse bunker.kdl")
}

#[test]
fn req_m3_001_asymmetric_eye_pose_encodes_tangents_and_matches_symmetric_desktop_baseline() {
    let bp = bunker_blueprint();
    let surface = ControlSurfaceState::new();
    let res = ResonanceInput::default();
    let rig = SceneRigState::from_baseline(&bp, &surface, &res);

    let (mut u, mut rig_buf) = rig.to_gpu_buffers(&bp, &surface, &res, 16.0 / 9.0);
    // Desktop baseline has zero asymmetric frustum offset
    assert_eq!(rig_buf.monolith_extra[2], 0.0);
    assert_eq!(rig_buf.monolith_extra[3], 0.0);

    // Apply Vision Pro left-eye asymmetric frustum (outer temporal tangent > inner nasal tangent)
    let left_eye = EyeViewPose {
        position: [-0.032, 1.68, 4.50],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        forward: [0.0, 0.0, -1.0],
        tangents: [1.15, 0.85, 0.95, 1.05], // tanL=1.15, tanR=0.85, tanT=0.95, tanB=1.05
        depth_proj: [0.0, 0.1],             // Reverse-Z infinite far, near = 0.1m
    };
    left_eye.apply_to_buffers(&mut u, &mut rig_buf);

    // Verify exact NDC corner reconstruction in Slang formula:
    // viewTan.x = offset_x + ndc.x * (camRightAspect.w * camPosFov.w)
    // viewTan.y = offset_y + ndc.y * camPosFov.w
    let span_x = u.cam_right_aspect[3] * u.cam_pos_fov[3];
    let span_y = u.cam_pos_fov[3];
    let off_x = rig_buf.monolith_extra[2];
    let off_y = rig_buf.monolith_extra[3];

    assert!(
        ((off_x - span_x) - (-1.15)).abs() < 1e-5,
        "ndc.x=-1 -> -tanL"
    );
    assert!(((off_x + span_x) - 0.85).abs() < 1e-5, "ndc.x=+1 -> +tanR");
    assert!(
        ((off_y - span_y) - (-1.05)).abs() < 1e-5,
        "ndc.y=-1 -> -tanB"
    );
    assert!(((off_y + span_y) - 0.95).abs() < 1e-5, "ndc.y=+1 -> +tanT");
    assert!((rig_buf.custom_params[5][1] - 0.1).abs() < 1e-6);
}

#[test]
fn req_m3_002_dnvp_72_byte_udp_packet_roundtrips_surface_resonance_and_edge_triggers() {
    let mut sender_surface = ControlSurfaceState::new();
    sender_surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.82);
    sender_surface.turn_knob(Lpd8Knob::MasterDimmer, 0.64);
    sender_surface.hit_pad(Lpd8Pad::Camera3, TimeUs(2_000_000));
    sender_surface.hit_pad(Lpd8Pad::Flash, TimeUs(2_500_000));
    sender_surface.hit_pad(Lpd8Pad::SendCue, TimeUs(2_500_000));

    let sender_res = ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(2_500_000),
        energy_rms: 0.58,
        energy_peak: 0.91,
        pulse_bpm: Some(126.0),
        cue_kind: Some("drop".to_string()),
        cue_at_time_us: Some(TimeUs(2_500_000)),
    };

    let pkt = DnvpPacket::from_live_state(&sender_surface, &sender_res, Some(5), 42, 1);
    let wire = pkt.to_bytes();
    assert_eq!(wire.len(), 72);

    let decoded = DnvpPacket::from_bytes(&wire).expect("decode valid 72B DNVP");
    assert_eq!(decoded.seq, 42);
    assert_eq!(decoded.pattern_index, Some(5));

    let mut recv_surface = ControlSurfaceState::new();
    let mut last_flash_seq = 0u8;
    let mut last_cue_seq = 0u8;
    let (recv_res, pat_idx) = decoded.apply_to_receiver(
        &mut recv_surface,
        TimeUs(10_000_000),
        &mut last_flash_seq,
        &mut last_cue_seq,
    );

    assert_eq!(pat_idx, Some(5));
    assert_eq!(recv_surface.active_camera_index, 2);
    assert!((recv_surface.effective_knob_unit(Lpd8Knob::CeilingIntensity) - 0.82).abs() < 1e-4);
    assert!((recv_surface.effective_knob_unit(Lpd8Knob::MasterDimmer) - 0.64).abs() < 1e-4);
    assert_eq!(recv_surface.last_flash_at, Some(TimeUs(10_000_000)));
    assert!((recv_res.energy_rms - 0.58).abs() < 1e-4);
    assert_eq!(recv_res.pulse_bpm, Some(126.0));
    assert_eq!(recv_res.cue_kind.as_deref(), Some("drop"));

    // Releasing override on sender (`override_mask = 0`) must restore receiver knob value cleanly!
    sender_surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(3_000_000));
    sender_surface.clear_manual_overrides();
    let pkt_rel = DnvpPacket::from_live_state(&sender_surface, &sender_res, Some(5), 43, 1);
    let _ = pkt_rel.apply_to_receiver(
        &mut recv_surface,
        TimeUs(10_500_000),
        &mut last_flash_seq,
        &mut last_cue_seq,
    );
    assert!(
        !recv_surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden,
        "released knob must clear overridden flag"
    );
    assert!(
        (recv_surface.effective_knob_unit(Lpd8Knob::CeilingIntensity) - 0.75).abs() < 1e-4,
        "released knob must restore sender baseline value (0.75) instead of sticking at 0.82"
    );

    // Reject truncated or wrong-magic packets cleanly
    assert!(DnvpPacket::from_bytes(&wire[..40]).is_none());
    let mut bad = wire;
    bad[0] = b'X';
    assert!(DnvpPacket::from_bytes(&bad).is_none());
}

#[test]
fn sec_f20_dnvp_hmac_sha256_signs_and_rejects_unauthenticated_or_tampered_packets() {
    // Action: mem_1CiUUHMrLzdykKhENDyDdy (Audit F-20)
    use night_core::DNVP_SIGNED_PACKET_BYTES;

    let mut sender_surface = ControlSurfaceState::new();
    sender_surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.91);
    let sender_res = ResonanceInput {
        playhead_time_us: TimeUs(3_000_000),
        energy_rms: 0.65,
        energy_peak: 0.88,
        pulse_bpm: Some(128.0),
        ..ResonanceInput::default()
    };
    let pkt = DnvpPacket::from_live_state(&sender_surface, &sender_res, Some(3), 101, 2);

    // Empty secret must be refused
    assert!(pkt.to_signed_bytes(b"").is_none());

    let secret = b"bunker-pair-secret-0123456789abcdef";
    let signed = pkt.to_signed_bytes(secret).expect("sign with valid secret");
    assert_eq!(signed.len(), DNVP_SIGNED_PACKET_BYTES);
    assert_eq!(&signed[0..4], b"DNV\x02");

    // Matching secret decodes cleanly
    let verified = DnvpPacket::from_signed_bytes(&signed, secret).expect("verify HMAC-SHA256");
    assert_eq!(verified, pkt);

    // Wrong secret, empty secret, plain 72B v1 packet, tampered body, or tampered MAC must all be rejected
    assert!(DnvpPacket::from_signed_bytes(&signed, b"wrong-secret").is_none());
    assert!(DnvpPacket::from_signed_bytes(&signed, b"").is_none());
    assert!(DnvpPacket::from_signed_bytes(&pkt.to_bytes(), secret).is_none());

    let mut flipped_body = signed;
    flipped_body[70] ^= 0x01; // attempt to spoof flash_seq
    assert!(DnvpPacket::from_signed_bytes(&flipped_body, secret).is_none());

    let mut flipped_tag = signed;
    flipped_tag[87] ^= 0x80;
    assert!(DnvpPacket::from_signed_bytes(&flipped_tag, secret).is_none());

    let mut trailing_garbage = signed.to_vec();
    trailing_garbage.push(0xAA);
    assert!(
        DnvpPacket::from_signed_bytes(&trailing_garbage, secret).is_none(),
        "signed DNVP v2 packet must reject trailing unauthenticated bytes"
    );
}
