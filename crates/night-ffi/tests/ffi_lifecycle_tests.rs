// Action: mem_1ChfL19xRwj9Jhkr6B8XEs, mem_1Chm3m3fva3YZL2Gvz4gGF
// Spec: docs/spec/08-visionos-immersive-space.md (REQ-M3-002), docs/spec/10-standalone-demo-and-i18n.md (REQ-W2F-003)

use night_core::{
    ControlSurfaceState, DnvpPacket, Lpd8Knob, RIG_GPU_BUFFER_BYTES, ResonanceInput, TimeUs,
};
use night_ffi::{
    NightEyeViewC, night_engine_active_pattern_index, night_engine_advance_frame,
    night_engine_effective_knob, night_engine_fill_eye_buffers, night_engine_free,
    night_engine_ingest_dnvp, night_engine_is_demo_enabled, night_engine_is_remote_live,
    night_engine_is_story_playing, night_engine_new, night_engine_pattern_count,
    night_engine_release_overrides, night_engine_rewind_story, night_engine_select_pattern,
    night_engine_set_demo_enabled, night_engine_set_exposure_scale, night_engine_set_knob,
    night_engine_set_story_playing, night_engine_trigger_flash,
};

#[test]
fn req_m3_002_ffi_engine_runs_story_patterns_stereo_eyes_and_live_dnvp_sync() {
    unsafe {
        let eng = night_engine_new(true);
        assert!(!eng.is_null());
        assert_eq!(night_engine_pattern_count(eng), 8);
        assert!(night_engine_is_story_playing(eng));
        assert!(!night_engine_is_remote_live(eng, 0.0));

        // Frame at t = 0.2s (dark intro) and t = 15.0s (cyber scanlines)
        night_engine_advance_frame(eng, 0.2);
        let left_eye = NightEyeViewC {
            position: [-0.031, 1.65, 4.5],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, -1.0],
            tangents: [1.10, 0.85, 0.95, 1.05],
            depth_proj: [0.0, 0.1],
        };
        let right_eye = NightEyeViewC {
            position: [0.031, 1.65, 4.5],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, -1.0],
            tangents: [0.85, 1.10, 0.95, 1.05],
            depth_proj: [0.0, 0.1],
        };
        let mut u_left = [0u8; 256];
        let mut r_left = [0u8; RIG_GPU_BUFFER_BYTES];
        let mut u_right = [0u8; 256];
        let mut r_right = [0u8; RIG_GPU_BUFFER_BYTES];

        assert!(night_engine_fill_eye_buffers(
            eng,
            &left_eye,
            u_left.as_mut_ptr(),
            r_left.as_mut_ptr()
        ));
        assert!(night_engine_fill_eye_buffers(
            eng,
            &right_eye,
            u_right.as_mut_ptr(),
            r_right.as_mut_ptr()
        ));
        assert_ne!(
            u_left, u_right,
            "left and right eyes must have distinct stereo camera positions"
        );
        assert_ne!(
            r_left, r_right,
            "left and right eyes must have distinct asymmetric frustum offsets"
        );

        // Advance to t = 15.0s -> showcase_32s switches to `06_cyber_scanlines` (index 5)
        night_engine_advance_frame(eng, 15.0);
        assert_eq!(night_engine_active_pattern_index(eng), 5);

        // Exposure comfort scale & manual pattern selection
        night_engine_set_exposure_scale(eng, 0.55);
        night_engine_set_story_playing(eng, false, 15.0);
        assert!(!night_engine_is_story_playing(eng));
        night_engine_select_pattern(eng, 7);
        assert_eq!(night_engine_active_pattern_index(eng), 7);
        night_engine_rewind_story(eng, 15.5);

        // Ingest live DNVP packet from Mac `dark-night` -> switches to remote live mode!
        let mut mac_surface = ControlSurfaceState::new();
        mac_surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.91);
        let mac_res = ResonanceInput {
            playhead_time_us: TimeUs(3_000_000),
            energy_rms: 0.72,
            energy_peak: 0.95,
            pulse_bpm: Some(128.0),
            ..ResonanceInput::default()
        };
        let pkt = DnvpPacket::from_live_state(&mac_surface, &mac_res, Some(2), 500, 1);
        let wire = pkt.to_bytes();
        assert!(night_engine_ingest_dnvp(
            eng,
            wire.as_ptr(),
            wire.len(),
            20.0
        ));
        assert!(night_engine_is_remote_live(eng, 20.5));
        assert!(
            !night_engine_is_remote_live(eng, 24.0),
            "remote status expires after 2.5s timeout"
        );
        assert_eq!(night_engine_active_pattern_index(eng), 2);

        // Restarting Mac `dark-night` resets seq back to 1 while still within 0.5s — must NOT be locked out!
        let pkt_restarted = DnvpPacket::from_live_state(&mac_surface, &mac_res, Some(6), 1, 1);
        let wire_restarted = pkt_restarted.to_bytes();
        assert!(
            night_engine_ingest_dnvp(eng, wire_restarted.as_ptr(), wire_restarted.len(), 20.6),
            "restarted Mac sender (seq=1 after seq=500) must be accepted immediately"
        );
        assert_eq!(night_engine_active_pattern_index(eng), 6);

        // Resuming standalone Story must clear prior remote knob overrides so Story curves drive scene!
        night_engine_set_story_playing(eng, true, 25.0);
        night_engine_rewind_story(eng, 25.0);
        night_engine_advance_frame(eng, 25.1);
        assert!(night_engine_is_story_playing(eng));

        night_engine_free(eng);
    }
}

#[test]
fn req_w2f_003_ffi_standalone_sculpt_controls_knobs_flash_demo_toggle_and_release() {
    unsafe {
        let eng = night_engine_new(false);
        assert!(!eng.is_null());
        assert!(night_engine_is_demo_enabled(eng));

        // Direct standalone knob sculpting (1 = CeilingIntensity, 3 = AccentMix)
        night_engine_set_knob(eng, 1, 0.88);
        night_engine_set_knob(eng, 3, 0.24);
        assert!((night_engine_effective_knob(eng, 1) - 0.88).abs() < 1e-4);
        assert!((night_engine_effective_knob(eng, 3) - 0.24).abs() < 1e-4);

        // Toggle demo pulse & trigger flash cleanly without Mac / MIDI hardware
        night_engine_set_demo_enabled(eng, false);
        assert!(!night_engine_is_demo_enabled(eng));
        night_engine_advance_frame(eng, 2.0);
        let mut u_before = [0u8; 256];
        let mut r_before = [0u8; RIG_GPU_BUFFER_BYTES];
        let eye = NightEyeViewC {
            position: [0.0, 1.65, 4.5],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, -1.0],
            tangents: [1.0, 1.0, 1.0, 1.0],
            depth_proj: [0.0, 0.1],
        };
        assert!(night_engine_fill_eye_buffers(
            eng,
            &eye,
            u_before.as_mut_ptr(),
            r_before.as_mut_ptr()
        ));

        night_engine_trigger_flash(eng, 2.05);
        night_engine_advance_frame(eng, 2.06);
        let mut u_flash = [0u8; 256];
        let mut r_flash = [0u8; RIG_GPU_BUFFER_BYTES];
        assert!(night_engine_fill_eye_buffers(
            eng,
            &eye,
            u_flash.as_mut_ptr(),
            r_flash.as_mut_ptr()
        ));
        assert_ne!(u_before, u_flash, "flash trigger must boost scene lighting");

        // Release manual overrides at t=30.0s glides smoothly over 0.35s (not a 1-frame snap)
        night_engine_set_knob(eng, 1, 0.02);
        night_engine_advance_frame(eng, 30.0);
        let mut u_override = [0u8; 256];
        let mut r_override = [0u8; RIG_GPU_BUFFER_BYTES];
        assert!(night_engine_fill_eye_buffers(
            eng,
            &eye,
            u_override.as_mut_ptr(),
            r_override.as_mut_ptr()
        ));

        night_engine_release_overrides(eng, 30.0);
        night_engine_advance_frame(eng, 30.12);
        let mut u_mid = [0u8; 256];
        let mut r_mid = [0u8; RIG_GPU_BUFFER_BYTES];
        assert!(night_engine_fill_eye_buffers(
            eng,
            &eye,
            u_mid.as_mut_ptr(),
            r_mid.as_mut_ptr()
        ));

        night_engine_advance_frame(eng, 35.0);
        let mut u_settled = [0u8; 256];
        let mut r_settled = [0u8; RIG_GPU_BUFFER_BYTES];
        assert!(night_engine_fill_eye_buffers(
            eng,
            &eye,
            u_settled.as_mut_ptr(),
            r_settled.as_mut_ptr()
        ));

        assert_ne!(
            u_mid, u_override,
            "0.12s after release must have moved away from manual override"
        );
        assert_ne!(
            u_mid, u_settled,
            "0.12s after release at t=30s must still be smoothly decaying, not snapped in 1 frame"
        );
        assert!(
            night_engine_effective_knob(eng, 1) > 0.70,
            "releasing overrides must restore baseline 0.75 ceiling intensity"
        );

        night_engine_free(eng);
    }
}

#[test]
fn req_win_004_ffi_standby_mac_camera_buffers_field_resonance_and_vision_light_protection() {
    use night_ffi::{
        night_engine_active_camera_index, night_engine_apply_vision_light,
        night_engine_camera_count, night_engine_encode_dnvp, night_engine_fill_camera_buffers,
        night_engine_fill_pad_leds, night_engine_has_lighting_override, night_engine_is_blackout,
        night_engine_is_knob_overridden, night_engine_new_standby, night_engine_set_active_camera,
        night_engine_set_blackout, night_engine_set_field_resonance,
        night_engine_trigger_field_cue,
    };

    unsafe {
        // 1. 静止起動: story=false, demo=false, camera=0 ("wide"), lighting override=false
        let eng = night_engine_new_standby();
        assert!(!eng.is_null());
        assert!(!night_engine_is_story_playing(eng));
        assert!(!night_engine_is_demo_enabled(eng));
        assert_eq!(night_engine_camera_count(eng), 4);
        assert_eq!(night_engine_active_camera_index(eng), 0);
        assert!(!night_engine_is_blackout(eng));
        assert!(!night_engine_has_lighting_override(eng));

        // 2. カメラ切替で単眼 256B Uniforms のカメラ座標が確実に変化する
        night_engine_advance_frame(eng, 0.0);
        let mut u_cam0 = [0u8; 256];
        let mut r_cam0 = [0u8; RIG_GPU_BUFFER_BYTES];
        assert!(night_engine_fill_camera_buffers(
            eng,
            16.0 / 9.0,
            u_cam0.as_mut_ptr(),
            r_cam0.as_mut_ptr()
        ));

        night_engine_set_active_camera(eng, 2);
        assert_eq!(night_engine_active_camera_index(eng), 2);
        night_engine_advance_frame(eng, 0.0);
        let mut u_cam2 = [0u8; 256];
        let mut r_cam2 = [0u8; RIG_GPU_BUFFER_BYTES];
        assert!(night_engine_fill_camera_buffers(
            eng,
            16.0 / 9.0,
            u_cam2.as_mut_ptr(),
            r_cam2.as_mut_ptr()
        ));
        assert_ne!(
            u_cam0, u_cam2,
            "switching camera 0 -> 2 must update monocular camera uniforms"
        );

        // 3. Lnx Create からの vision.light 適用と Blackout ON 時のノブ値保護
        assert!(night_engine_apply_vision_light(
            eng, 4.75, true, // ceiling -> k1 = 1.0
            0.80, true, // floor -> k4 = 0.8
            0.0, false, 0.0, false, false, // blackout
            false, // released
            1.0,
        ));
        assert!(night_engine_has_lighting_override(eng));
        assert!(night_engine_is_knob_overridden(eng, 1));
        assert!((night_engine_effective_knob(eng, 1) - 1.0).abs() < 1e-4);

        // Blackout ON (ceiling: 0.0, floor: 0.0, blackout: true) でも K1=1.0 は潰れない
        assert!(night_engine_apply_vision_light(
            eng, 0.0, true, 0.0, true, 0.0, false, 0.0, false, true, false, 1.5,
        ));
        assert!(night_engine_is_blackout(eng));
        assert!((night_engine_effective_knob(eng, 1) - 1.0).abs() < 1e-4);

        night_engine_set_blackout(eng, false);
        assert!(!night_engine_is_blackout(eng));

        // 4. club-field (sound.* 4ステム合成値 + .pulse + .cue) のライブ共鳴注入
        night_engine_set_field_resonance(eng, true, 0.65, 0.92, 126.0, true, true, 8.0, true, 2.0);
        let drop_kind = b"drop";
        night_engine_trigger_field_cue(eng, drop_kind.as_ptr(), drop_kind.len(), 2.0);
        night_engine_advance_frame(eng, 2.05);

        let mut leds = [0u8; 24];
        assert!(night_engine_fill_pad_leds(eng, leds.as_mut_ptr()));
        assert!(
            leds.iter().any(|&b| b > 0),
            "pad LEDs must reflect active camera/rig state"
        );

        let mut small = [0xAAu8; 64];
        assert_eq!(
            night_engine_encode_dnvp(eng, 1, 0, small.as_mut_ptr(), small.len()),
            0,
            "buffer smaller than 72B DNVP_PACKET_BYTES must be rejected without writing"
        );
        assert!(small.iter().all(|&b| b == 0xAA));

        let mut dnvp = [0u8; night_core::DNVP_PACKET_BYTES];
        let n = night_engine_encode_dnvp(eng, 1, 0, dnvp.as_mut_ptr(), dnvp.len());
        assert_eq!(n, night_core::DNVP_PACKET_BYTES);

        let rx_eng = night_engine_new(false);
        assert!(night_engine_ingest_dnvp(rx_eng, dnvp.as_ptr(), n, 3.0));
        night_engine_free(rx_eng);

        night_engine_free(eng);
    }
}

#[test]
fn sec_f17_extreme_story_beat_never_overflows_i64_or_freezes_shader_elapsed_time() {
    // Action: mem_1CiUUHMrLzdykKhENDyDdy (Audit F-17)
    use night_ffi::{
        night_engine_fill_camera_buffers, night_engine_new_standby,
        night_engine_set_field_resonance,
    };

    unsafe {
        let eng = night_engine_new_standby();
        assert!(!eng.is_null());

        // 1. Peer sends huge or f32-precision-freezing story_beat (1e20, 10_000_000 @ 120 BPM, 10_000 @ 1 BPM)
        // -> must NOT freeze 120fps f32 shader time!
        for (bpm, beat, t0) in [
            (120.0, 1.0e20, 10.0),
            (120.0, 10_000_000.0, 20.0),
            (1.0, 10_000.0, 30.0),
            (120.0, 64_800.0, 40.0), // exact 9h valid max boundary
        ] {
            night_engine_set_field_resonance(eng, true, 0.5, 0.8, bpm, true, true, beat, true, t0);
            night_engine_advance_frame(eng, t0);
            let mut u_a = [0u8; 256];
            let mut r_a = [0u8; RIG_GPU_BUFFER_BYTES];
            assert!(night_engine_fill_camera_buffers(
                eng,
                16.0 / 9.0,
                u_a.as_mut_ptr(),
                r_a.as_mut_ptr()
            ));

            night_engine_advance_frame(eng, t0 + (1.0 / 120.0));
            let mut u_b = [0u8; 256];
            let mut r_b = [0u8; RIG_GPU_BUFFER_BYTES];
            assert!(night_engine_fill_camera_buffers(
                eng,
                16.0 / 9.0,
                u_b.as_mut_ptr(),
                r_b.as_mut_ptr()
            ));
            let t_a = f32::from_le_bytes(u_a[44..48].try_into().unwrap());
            let t_b = f32::from_le_bytes(u_b[44..48].try_into().unwrap());
            assert!(
                t_b > t_a && t_b <= 40_000.0,
                "120fps shader cam_up_time[3] must advance without f32 freeze for bpm={bpm}, beat={beat} (t_a={t_a}, t_b={t_b})"
            );
        }

        // 2. Immediately following normal story_beat (0.0) must NEVER overflow signed i64 drift calculation
        night_engine_set_field_resonance(eng, true, 0.5, 0.8, 120.0, true, true, 0.0, true, 50.0);
        night_engine_advance_frame(eng, 50.0);

        night_engine_free(eng);
    }
}

#[test]
fn sec_f20_ffi_dnvp_secret_rejects_unsigned_forged_and_replayed_packets_until_key_rotation() {
    // Action: mem_1CiUUHMrLzdykKhENDyDdy (Audit F-20)
    use night_core::DNVP_SIGNED_PACKET_BYTES;
    use night_ffi::{night_engine_encode_dnvp, night_engine_set_dnvp_secret};

    unsafe {
        let tx = night_engine_new(false);
        let rx = night_engine_new(true); // Story playing = true
        let key = b"vision-pair-key-2026";
        assert!(night_engine_set_dnvp_secret(tx, key.as_ptr(), key.len()));
        assert!(night_engine_set_dnvp_secret(rx, key.as_ptr(), key.len()));

        // 1. Unauthenticated 72B DNV\x01 packet with seq=99999 and flash_seq=1 must be rejected with ZERO state change!
        let mut spoof_surface = ControlSurfaceState::new();
        spoof_surface.blackout = true;
        let spoof_v1 = DnvpPacket::from_live_state(
            &spoof_surface,
            &ResonanceInput::default(),
            Some(7),
            99_999,
            1,
        )
        .to_bytes();
        assert!(!night_engine_ingest_dnvp(
            rx,
            spoof_v1.as_ptr(),
            spoof_v1.len(),
            5.0
        ));
        assert!(!night_engine_is_remote_live(rx, 5.0));
        assert!(
            night_engine_is_story_playing(rx),
            "rejected packet must not pause local Story playback"
        );

        // 2. Forged 88B DNV\x02 packet signed with wrong key must also be rejected without advancing last_remote_seq
        let forged_v2 = DnvpPacket::from_live_state(
            &spoof_surface,
            &ResonanceInput::default(),
            Some(7),
            99_999,
            1,
        )
        .to_signed_bytes(b"attacker-wrong-key")
        .unwrap();
        assert!(!night_engine_ingest_dnvp(
            rx,
            forged_v2.as_ptr(),
            forged_v2.len(),
            5.1
        ));
        assert!(!night_engine_is_remote_live(rx, 5.1));
        assert!(night_engine_is_story_playing(rx));

        // 3. Legitimate Mac packets seq=10 and seq=11 are accepted!
        night_engine_select_pattern(tx, 3);
        let mut signed_10 = [0u8; DNVP_SIGNED_PACKET_BYTES];
        let written_10 =
            night_engine_encode_dnvp(tx, 10, 1, signed_10.as_mut_ptr(), signed_10.len());
        assert_eq!(written_10, DNVP_SIGNED_PACKET_BYTES);
        assert!(night_engine_ingest_dnvp(
            rx,
            signed_10.as_ptr(),
            written_10,
            5.2
        ));
        assert!(night_engine_is_remote_live(rx, 5.2));
        assert_eq!(night_engine_active_pattern_index(rx), 3);

        night_engine_select_pattern(tx, 4);
        let mut signed_11 = [0u8; DNVP_SIGNED_PACKET_BYTES];
        let written_11 =
            night_engine_encode_dnvp(tx, 11, 2, signed_11.as_mut_ptr(), signed_11.len());
        assert!(night_engine_ingest_dnvp(
            rx,
            signed_11.as_ptr(),
            written_11,
            5.3
        ));
        assert_eq!(night_engine_active_pattern_index(rx), 4);

        // 4. Captured signed packets (seq=10 or duplicate seq=11) replayed while live, AFTER advance_frame >2.5s timeout,
        // AND AFTER set_story_playing(true) MUST ALL be rejected!
        assert!(!night_engine_ingest_dnvp(
            rx,
            signed_11.as_ptr(),
            written_11,
            5.35
        ));
        assert!(!night_engine_ingest_dnvp(
            rx,
            signed_10.as_ptr(),
            written_10,
            5.4
        ));
        night_engine_advance_frame(rx, 5.5);
        // Simulate real visionOS 90fps render loop crossing >2.5s remote idle timeout:
        night_engine_advance_frame(rx, 12.0);
        assert!(!night_engine_is_remote_live(rx, 12.0));
        assert!(!night_engine_ingest_dnvp(
            rx,
            signed_10.as_ptr(),
            written_10,
            12.01
        ));
        assert!(!night_engine_ingest_dnvp(
            rx,
            signed_11.as_ptr(),
            written_11,
            12.02
        ));
        // Simulate user pressing Story Play, followed by replay attempt:
        night_ffi::night_engine_set_story_playing(rx, true, 12.05);
        assert!(!night_engine_ingest_dnvp(
            rx,
            signed_11.as_ptr(),
            written_11,
            12.06
        ));
        assert!(
            night_engine_is_story_playing(rx),
            "replayed packet after Story Play must be rejected and leave Story playing"
        );
        assert_eq!(
            night_engine_active_pattern_index(rx),
            4,
            "replayed older packet must not roll back pattern or re-trigger flash"
        );

        // 5. Rotating pairing key resets monotonic seq floor so a freshly paired sender starting at seq=1 succeeds!
        let rotated = b"vision-rotated-key-2026";
        assert!(night_engine_set_dnvp_secret(
            tx,
            rotated.as_ptr(),
            rotated.len()
        ));
        assert!(night_engine_set_dnvp_secret(
            rx,
            rotated.as_ptr(),
            rotated.len()
        ));
        night_engine_select_pattern(tx, 1);
        let mut signed_fresh = [0u8; DNVP_SIGNED_PACKET_BYTES];
        let written_fresh =
            night_engine_encode_dnvp(tx, 1, 1, signed_fresh.as_mut_ptr(), signed_fresh.len());
        assert!(night_engine_ingest_dnvp(
            rx,
            signed_fresh.as_ptr(),
            written_fresh,
            13.0
        ));
        assert_eq!(night_engine_active_pattern_index(rx), 1);

        night_engine_free(tx);
        night_engine_free(rx);
    }
}
