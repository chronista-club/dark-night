// Action: mem_1ChfL19xRwj9Jhkr6B8XEs
// Spec: docs/spec/08-visionos-immersive-space.md (REQ-M3-002)

use night_core::{
    ControlSurfaceState, DnvpPacket, Lpd8Knob, RIG_GPU_BUFFER_BYTES, ResonanceInput, TimeUs,
};
use night_ffi::{
    NightEyeViewC, night_engine_active_pattern_index, night_engine_advance_frame,
    night_engine_fill_eye_buffers, night_engine_free, night_engine_ingest_dnvp,
    night_engine_is_remote_live, night_engine_is_story_playing, night_engine_new,
    night_engine_pattern_count, night_engine_rewind_story, night_engine_select_pattern,
    night_engine_set_exposure_scale, night_engine_set_story_playing,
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
