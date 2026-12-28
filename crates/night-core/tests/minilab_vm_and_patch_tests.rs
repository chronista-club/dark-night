//! Arturia MiniLab mkII Gear VM (クッション①) × SpaceControlPatch (クッション②) の TDD テスト。
//! Action: `mem_1CiTQercLpu5Vex4Qt4WcC` (Spec: `docs/spec/13-minilab-gear-vm.md`)

use night_core::{
    CEILING_OVERVIEW_CELLS, CEILING_OVERVIEW_RGB_BYTES, ControlSurfaceState, FieldVisionPlanner,
    GearControlEvent, Lpd8InputEvent, Lpd8Knob, Lpd8Pad, MiniLabLedColor, MiniLabVm,
    ResonanceInput, Rgb8, SceneRigState, SpaceBlueprint, SpacePatchOutcome, TimeUs,
    VISION_LIGHT_SLOT, apply_gear_event_to_surface, apply_lpd8_event_to_surface,
    apply_vision_directive, derive_ceiling_overview_srgb_112, derive_minilab_pad_colors,
    encode_minilab_pad_led_sysex, pad_control_id, parse_vision_directive, quantize_rgb_to_minilab,
};

#[test]
fn pad_led_sysex_and_8color_quantizer_match_lean_proof_and_dark_night_palette() {
    // REQ-MLAB-002: Dark floor (< 24) maps to Off, DarkNight semantic colors map to exact 8 hardware colors
    assert_eq!(quantize_rgb_to_minilab(Rgb8::OFF), MiniLabLedColor::Off);
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(12, 18, 23)),
        MiniLabLedColor::Off
    );
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(235, 245, 255)),
        MiniLabLedColor::White
    );
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(16, 30, 56)),
        MiniLabLedColor::Blue
    );
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(255, 36, 64)),
        MiniLabLedColor::Red
    );
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(10, 96, 120)),
        MiniLabLedColor::Cyan
    );
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(255, 159, 46)),
        MiniLabLedColor::Yellow
    );
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(20, 220, 80)),
        MiniLabLedColor::Green
    );
    assert_eq!(
        quantize_rgb_to_minilab(Rgb8::new(220, 40, 220)),
        MiniLabLedColor::Magenta
    );

    // Every encoded 12-byte SysEx frame starts with 0xF0, ends with 0xF7, and keeps all payload bytes < 128
    for pad_idx in 0..16u8 {
        for color in [
            MiniLabLedColor::Off,
            MiniLabLedColor::Red,
            MiniLabLedColor::Green,
            MiniLabLedColor::Yellow,
            MiniLabLedColor::Blue,
            MiniLabLedColor::Magenta,
            MiniLabLedColor::Cyan,
            MiniLabLedColor::White,
        ] {
            let frame = encode_minilab_pad_led_sysex(pad_idx, color).expect("0..16 must be valid");
            assert_eq!(frame.len(), 12);
            assert_eq!(frame[0], 0xF0);
            assert_eq!(frame[11], 0xF7);
            assert_eq!(
                &frame[1..9],
                &[0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x10]
            );
            assert_eq!(frame[9], 0x70 + pad_idx);
            assert!(frame[1..11].iter().all(|&b| b < 128));
        }
    }
    assert!(encode_minilab_pad_led_sysex(16, MiniLabLedColor::White).is_none());
    assert_eq!(pad_control_id(0), Some(0x70));
    assert_eq!(pad_control_id(15), Some(0x7F));
    assert_eq!(pad_control_id(16), None);
}

#[test]
fn relative_and_absolute_encoders_decode_without_value_jump() {
    let mut vm = MiniLabVm::new();

    // Factory Memory 8: Encoder 1 (CC 112) & Encoder 9 (CC 114) are Relative #1 (64-centered)
    assert_eq!(
        vm.decode_packet(&[0xB0, 112, 65]),
        vec![GearControlEvent::EncoderDelta { index: 0, ticks: 1 }]
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 112, 61]),
        vec![GearControlEvent::EncoderDelta {
            index: 0,
            ticks: -3
        }]
    );
    assert!(vm.decode_packet(&[0xB0, 112, 64]).is_empty());

    assert_eq!(
        vm.decode_packet(&[0xB0, 114, 66]),
        vec![GearControlEvent::EncoderDelta { index: 8, ticks: 2 }]
    );

    // Encoder 2 (CC 74) is Absolute out of the box
    let evs = vm.decode_packet(&[0xB0, 74, 127]);
    assert_eq!(
        evs,
        vec![GearControlEvent::KnobAbsolute {
            index: 1,
            normalized: 1.0
        }]
    );

    // Push clicks on Enc 1 (CC 113) and Enc 9 (CC 115)
    assert_eq!(
        vm.decode_packet(&[0xB0, 113, 127]),
        vec![GearControlEvent::EncoderPush {
            index: 0,
            pressed: true
        }]
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 113, 0]),
        vec![GearControlEvent::EncoderPush {
            index: 0,
            pressed: false
        }]
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 115, 127]),
        vec![GearControlEvent::EncoderPush {
            index: 8,
            pressed: true
        }]
    );

    // Shift + Enc 1 (ctrl 0x32 = CC 7 -> MasterDimmer idx 7) & Shift + Enc 9 (ctrl 0x35 = CC 116 -> ResonanceBlend idx 6)
    assert_eq!(
        vm.decode_packet(&[0xB0, 7, 127]),
        vec![GearControlEvent::KnobAbsolute {
            index: 7,
            normalized: 1.0
        }]
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 116, 0]),
        vec![GearControlEvent::KnobAbsolute {
            index: 6,
            normalized: 0.0
        }]
    );

    // Working Memory reply switches Encoder 2 (ctrl 0x01) to Relative #2 (opt = 0x02, 2's complement)
    assert!(
        vm.decode_packet(&[
            0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x06, 0x01, 0x02, 0xF7
        ])
        .is_empty()
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 74, 0x7E]),
        vec![GearControlEvent::EncoderDelta {
            index: 1,
            ticks: -2
        }]
    );
}

#[test]
fn pad_bank1_ch10_notes_and_bank2_switched_ccs_never_collide_with_low_octave_keyboard() {
    let mut vm = MiniLabVm::new();

    // Pad 1 on ch 10 (status 0x99, note 36) -> PadPress(0)
    assert_eq!(
        vm.decode_packet(&[0x99, 36, 110]),
        vec![GearControlEvent::PadPress {
            index: 0,
            velocity: 110
        }]
    );
    assert_eq!(
        vm.decode_packet(&[0x89, 36, 0]),
        vec![GearControlEvent::PadRelease { index: 0 }]
    );

    // 25-key keyboard at Oct -2 sends Note 36 on ch 1 (status 0x90) -> KeyOn, NEVER PadPress!
    assert_eq!(
        vm.decode_packet(&[0x90, 36, 95]),
        vec![GearControlEvent::KeyOn {
            channel: 0,
            note: 36,
            velocity: 95
        }]
    );
    // Velocity-0 NoteOn (MIDI 1.0 running-status release) -> KeyOff
    assert_eq!(
        vm.decode_packet(&[0x90, 36, 0]),
        vec![GearControlEvent::KeyOff {
            channel: 0,
            note: 36
        }]
    );

    // Bank 2 Pads 9..16 (Switched CC 22..29) -> PadPress(8..16) / PadRelease(8..16)
    assert_eq!(
        vm.decode_packet(&[0xB0, 22, 127]),
        vec![GearControlEvent::PadPress {
            index: 8,
            velocity: 127
        }]
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 22, 0]),
        vec![GearControlEvent::PadRelease { index: 8 }]
    );
}

#[test]
fn touch_strips_decode_pitch_bend_and_mod_cc1() {
    let mut vm = MiniLabVm::new();

    // Center pitch bend (8192 = LSB 0x00, MSB 0x40) -> 0.0
    assert_eq!(
        vm.decode_packet(&[0xE0, 0x00, 0x40]),
        vec![GearControlEvent::PitchBend { bipolar: 0.0 }]
    );
    // Max pitch bend (16383 = 0x7F, 0x7F) -> +1.0
    let max_ev = vm.decode_packet(&[0xE0, 0x7F, 0x7F]);
    assert_eq!(max_ev.len(), 1);
    match max_ev[0] {
        GearControlEvent::PitchBend { bipolar } => assert!((bipolar - 1.0).abs() < 1e-4),
        other => panic!("expected PitchBend, got {other:?}"),
    }

    // Mod strip (CC 1) -> ModStrip
    assert_eq!(
        vm.decode_packet(&[0xB0, 1, 127]),
        vec![GearControlEvent::ModStrip { normalized: 1.0 }]
    );
}

#[test]
fn led_shadow_diff_memory_recall_resync_and_quiesce_cleanup() {
    let mut vm = MiniLabVm::new();

    // REQ-MLAB-001: Probe burst contains ONLY read-only Working Memory GET (cmd = 0x01) frames
    let probes = vm.build_working_memory_probe_sysex();
    assert!(!probes.is_empty());
    for frame in &probes {
        assert_eq!(frame[0], 0xF0);
        assert_eq!(
            frame[6], 0x01,
            "must be read-only GET (0x01), never Flash write"
        );
        assert_eq!(frame[7], 0x00, "must target Working Memory (0x00)");
        assert_eq!(*frame.last().unwrap(), 0xF7);
    }

    let mut desired = [Rgb8::OFF; 16];
    desired[0] = Rgb8::new(235, 245, 255); // White
    desired[8] = Rgb8::new(20, 220, 80); // Green

    // Initial sync sends all 16 pads; repeat sync sends 0; single pad edit sends 1
    let first = vm.sync_pad_leds(&desired);
    assert_eq!(first.len(), 16);
    assert!(vm.sync_pad_leds(&desired).is_empty());

    desired[1] = Rgb8::new(255, 36, 64); // Red
    let diff = vm.sync_pad_leds(&desired);
    assert_eq!(diff.len(), 1);
    assert_eq!(diff[0][9], 0x71);
    assert_eq!(diff[0][10], MiniLabLedColor::Red.to_sysex_byte());

    // Hold a keyboard note + non-zero PitchBend, then simulate onboard Shift+Pad Memory Recall SysEx (cmd 0x05)
    let _ = vm.decode_packet(&[0x90, 60, 100, 0xE0, 0x7F, 0x7F]);
    let recall_events = vm.decode_packet(&[0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x05, 0x02, 0xF7]);
    assert_eq!(
        recall_events,
        vec![
            GearControlEvent::KeyOff {
                channel: 0,
                note: 60
            },
            GearControlEvent::PitchBend { bipolar: 0.0 },
        ]
    );
    assert!(vm.take_reprobe_needed());
    // Shadow was invalidated, so next sync re-projects all 16 pad LEDs
    assert_eq!(vm.sync_pad_leds(&desired).len(), 16);

    // Hold another note + downward PitchBend and trigger Quiesce -> drains held note + PitchBend(0.0) AND returns 16 Off LED frames
    let _ = vm.decode_packet(&[0x90, 64, 90, 0xE0, 0x00, 0x00]);
    let (quiesce_events, off_frames) = vm.quiesce();
    assert_eq!(
        quiesce_events,
        vec![
            GearControlEvent::KeyOff {
                channel: 0,
                note: 64
            },
            GearControlEvent::PitchBend { bipolar: 0.0 },
        ]
    );
    assert_eq!(off_frames.len(), 16);
    assert!(off_frames.iter().all(|f| f[10] == 0x00));

    // Unplug without Quiesce while holding Bank 2 CC 22, Enc 1 Push CC 113, and Key 60:
    // reset_session() must drain held KeyOff and clear latches so reconnect press fires immediately.
    let _ = vm.decode_packet(&[0xB0, 22, 127, 0xB0, 113, 127, 0x90, 60, 100]);
    assert_ne!(vm.active_notes_bitmap()[60 / 8] & (1 << (60 % 8)), 0);

    // Multi-channel same-note hold (ch1 60 + ch2 60): releasing ch1 must keep note 60 active in bitmap
    let _ = vm.decode_packet(&[0x91, 60, 100, 0x80, 60, 0]);
    assert_ne!(
        vm.active_notes_bitmap()[60 / 8] & (1 << (60 % 8)),
        0,
        "ch2 still holds note 60, so bitmap bit 60 must remain set"
    );

    let drained = vm.reset_session();
    assert_eq!(vm.active_notes_bitmap(), [0u8; 16]);
    assert_eq!(
        drained,
        vec![GearControlEvent::KeyOff {
            channel: 1,
            note: 60
        }]
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 22, 127]),
        vec![GearControlEvent::PadPress {
            index: 8,
            velocity: 127
        }]
    );
    assert_eq!(
        vm.decode_packet(&[0xB0, 113, 127]),
        vec![GearControlEvent::EncoderPush {
            index: 0,
            pressed: true
        }]
    );
}

#[test]
fn space_control_patch_routes_minilab_and_preserves_lpd8_compatibility() {
    let mut surface = ControlSurfaceState::new();
    let t0 = TimeUs(1_000_000);

    // Encoder 1 starts at 0.75; -2 Relative ticks gently nudge CeilingIntensity without jumping to 0.50
    let out = apply_gear_event_to_surface(
        &mut surface,
        GearControlEvent::EncoderDelta {
            index: 0,
            ticks: -2,
        },
        t0,
    );
    assert_eq!(out, SpacePatchOutcome::SurfaceChanged);
    let ceil = surface.effective_knob_unit(Lpd8Knob::CeilingIntensity);
    assert!(
        ceil > 0.70 && ceil < 0.75,
        "expected smooth nudge, got {ceil}"
    );

    // Bank 2 Pad 11 (index 10 -> pattern 2) selects Luau pattern #2
    let pat_out = apply_gear_event_to_surface(
        &mut surface,
        GearControlEvent::PadPress {
            index: 10,
            velocity: 100,
        },
        t0,
    );
    assert_eq!(pat_out, SpacePatchOutcome::SelectPattern(2));

    // Encoder 1 Push releases scene overrides
    let _ = apply_gear_event_to_surface(
        &mut surface,
        GearControlEvent::EncoderPush {
            index: 0,
            pressed: true,
        },
        TimeUs(2_000_000),
    );
    assert!(!surface.knobs[0].overridden);

    // Encoder 9 Push steps to next pattern
    assert_eq!(
        apply_gear_event_to_surface(
            &mut surface,
            GearControlEvent::EncoderPush {
                index: 8,
                pressed: true
            },
            TimeUs(2_100_000),
        ),
        SpacePatchOutcome::StepPattern(1)
    );

    // Legacy LPD8 compatibility remains intact
    let lpd8_out = apply_lpd8_event_to_surface(
        &mut surface,
        Lpd8InputEvent::Pad(Lpd8Pad::Camera3),
        TimeUs(2_200_000),
    );
    assert_eq!(lpd8_out, SpacePatchOutcome::SurfaceChanged);
    assert_eq!(surface.active_camera_index, 2);

    // Dual-bank 16-pad LED projection highlights Camera 3 on Bank 1 and Pattern 2 on Bank 2
    let leds16 = derive_minilab_pad_colors(&surface, Some(2), 8);
    assert_eq!(quantize_rgb_to_minilab(leds16[2]), MiniLabLedColor::White);
    assert_eq!(quantize_rgb_to_minilab(leds16[0]), MiniLabLedColor::Blue);
    assert_eq!(quantize_rgb_to_minilab(leds16[10]), MiniLabLedColor::Green);
    assert_eq!(quantize_rgb_to_minilab(leds16[8]), MiniLabLedColor::Blue);
}

#[test]
fn req_mlab_004_derives_112_panel_ceiling_overview_srgb_and_honors_blackout_and_dimmer() {
    let kdl = include_str!("../../../clubs/bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(kdl).expect("bunker.kdl must parse");
    let mut surface = ControlSurfaceState::new();
    let res = ResonanceInput::default();
    let mut rig = SceneRigState::from_baseline(&bp, &surface, &res);

    // 1. Origin procedural baseline (cell_mode_mix == 0): emits non-zero sRGB across 112 cells
    assert_eq!(CEILING_OVERVIEW_CELLS, 112);
    assert_eq!(CEILING_OVERVIEW_RGB_BYTES, 336);
    let baseline = derive_ceiling_overview_srgb_112(&bp, &surface, &rig, &res);
    assert_eq!(baseline.len(), 336);
    let sum_base: u64 = baseline.iter().map(|&b| u64::from(b)).sum();
    assert!(
        sum_base > 0,
        "lit ceiling must produce non-zero overview sRGB"
    );
    assert!(
        baseline.iter().all(|&b| b < 240),
        "75% standby HDR must preserve sRGB headroom instead of hard-clipping to 255"
    );

    // Turning CeilingIntensity from 0.75 -> 1.00 strictly increases overview brightness
    let mut full_surface = ControlSurfaceState::new();
    full_surface.turn_knob(Lpd8Knob::CeilingIntensity, 1.0);
    let full_rig = SceneRigState::from_baseline(&bp, &full_surface, &res);
    let full_srgb = derive_ceiling_overview_srgb_112(&bp, &full_surface, &full_rig, &res);
    let sum_full: u64 = full_srgb.iter().map(|&b| u64::from(b)).sum();
    assert!(
        sum_full > sum_base,
        "100% ceiling ({sum_full}) must render brighter than 75% standby ({sum_base})"
    );

    // 2. cell_mode = 0.0 + partial cell weight w = 0.65 (01_bunker_breathe.luau breathing overlay)
    // must blend cell HDR onto procedural grid instead of ignoring cells when cell_mode == 0!
    let mut breathe_rig = SceneRigState::from_baseline(&bp, &surface, &res);
    breathe_rig.set_cell_mode(0.0);
    breathe_rig.clear_cells([0.0, 0.0, 0.0], 0.0);
    let no_overlay = derive_ceiling_overview_srgb_112(&bp, &surface, &breathe_rig, &res);
    breathe_rig.set_cell(0, 0, [10.0, 8.0, 2.0], 0.65);
    let with_overlay = derive_ceiling_overview_srgb_112(&bp, &surface, &breathe_rig, &res);
    assert!(
        with_overlay[0] > no_overlay[0],
        "cell_mode=0 with cell.w=0.65 must visibly brighten cell (0,0): got {} vs {}",
        with_overlay[0],
        no_overlay[0]
    );

    // 3. cell_mode = 1.0 respects partial weight w = 0.25 vs w = 1.0 (shader lerp(0, cell, w))
    rig.set_cell_mode(1.0);
    rig.clear_cells([0.0, 0.0, 0.0], 1.0);
    rig.set_cell(0, 0, [4.0, 2.0, 0.5], 0.25);
    rig.set_cell(0, 2, [4.0, 2.0, 0.5], 1.0);
    let custom = derive_ceiling_overview_srgb_112(&bp, &surface, &rig, &res);
    assert!(
        custom[0] > 0 && custom[0] < custom[6],
        "w=0.25 ({}) must render strictly dimmer than w=1.0 ({})",
        custom[0],
        custom[6]
    );
    assert_eq!(&custom[3..6], &[0, 0, 0]);

    // 4. MasterDimmer = 0.5 must NOT double-multiply dimmer on procedural panels, and Dimmer = 0.0 zeroes all 336B
    let mut half_dim_surface = ControlSurfaceState::new();
    half_dim_surface.turn_knob(Lpd8Knob::MasterDimmer, 0.5);
    let half_rig = SceneRigState::from_baseline(&bp, &half_dim_surface, &res);
    let half_srgb = derive_ceiling_overview_srgb_112(&bp, &half_dim_surface, &half_rig, &res);
    let sum_half: u64 = half_srgb.iter().map(|&b| u64::from(b)).sum();
    // With single dimmer (0.5x linear + Reinhard + gamma 1/2.2), sum_half is > 72% of sum_base; double-dimming drops < 60%
    assert!(
        sum_half * 100 > sum_base * 70 && sum_half < sum_base,
        "50% MasterDimmer ({sum_half}) must scale linearly without double-dimming vs 100% ({sum_base})"
    );

    let mut zero_dim_surface = ControlSurfaceState::new();
    zero_dim_surface.turn_knob(Lpd8Knob::MasterDimmer, 0.0);
    let zero_rig = SceneRigState::from_baseline(&bp, &zero_dim_surface, &res);
    let zero_srgb = derive_ceiling_overview_srgb_112(&bp, &zero_dim_surface, &zero_rig, &res);
    assert!(zero_srgb.iter().all(|&b| b == 0));

    // 5. Blackout zeroes all 112 panels immediately
    surface.blackout = true;
    let black = derive_ceiling_overview_srgb_112(&bp, &surface, &rig, &res);
    assert!(black.iter().all(|&b| b == 0));
}

#[test]
fn pitch_bend_tension_swells_ice_blue_upward_ducks_warm_amber_downward_without_knob_override() {
    let kdl = include_str!("../../../clubs/bunker.kdl");
    let bp = SpaceBlueprint::parse_kdl(kdl).expect("bunker.kdl must parse");
    let mut surface = ControlSurfaceState::new();
    let res = ResonanceInput::default();
    let t0 = TimeUs(1_000_000);

    let rig_neutral = SceneRigState::from_baseline(&bp, &surface, &res);
    let srgb_neutral = derive_ceiling_overview_srgb_112(&bp, &surface, &rig_neutral, &res);
    let sum_neutral: u64 = srgb_neutral.iter().map(|&b| u64::from(b)).sum();

    // 1. Upward bend (+1.0): zero knob overrides, zero flash trigger, brighter HDR swell + cool ice-blue shift
    let out_up = apply_gear_event_to_surface(
        &mut surface,
        GearControlEvent::PitchBend { bipolar: 1.0 },
        t0,
    );
    assert_eq!(out_up, SpacePatchOutcome::SurfaceChanged);
    assert!(
        surface.knobs.iter().all(|k| !k.overridden),
        "Pitch bend must never pollute manual knob override flags"
    );
    assert_eq!(
        surface.last_flash_at, None,
        "Pitch bend must not fire discrete strobe flash at strip ends"
    );
    let rig_up = SceneRigState::from_baseline(&bp, &surface, &res);
    let srgb_up = derive_ceiling_overview_srgb_112(&bp, &surface, &rig_up, &res);
    let sum_up: u64 = srgb_up.iter().map(|&b| u64::from(b)).sum();
    assert!(
        sum_up > sum_neutral,
        "upward pitch bend ({sum_up}) must swell brighter than neutral ({sum_neutral})"
    );
    let r_up: u64 = srgb_up.iter().step_by(3).map(|&b| u64::from(b)).sum();
    let b_up: u64 = srgb_up
        .iter()
        .skip(2)
        .step_by(3)
        .map(|&b| u64::from(b))
        .sum();
    assert!(
        b_up > r_up,
        "upward pitch bend must shift toward cool ice-blue (b={b_up}, r={r_up})"
    );

    // 2. Downward bend (-1.0): atmospheric ducking (dimmer than neutral, > 0) + warm amber shift (r > b)
    let _ = apply_gear_event_to_surface(
        &mut surface,
        GearControlEvent::PitchBend { bipolar: -1.0 },
        t0,
    );
    let rig_down = SceneRigState::from_baseline(&bp, &surface, &res);
    let srgb_down = derive_ceiling_overview_srgb_112(&bp, &surface, &rig_down, &res);
    let sum_down: u64 = srgb_down.iter().map(|&b| u64::from(b)).sum();
    assert!(
        sum_down > 0 && sum_down < sum_neutral,
        "downward pitch bend ({sum_down}) must duck below neutral ({sum_neutral}) without full blackout"
    );
    let r_down: u64 = srgb_down.iter().step_by(3).map(|&b| u64::from(b)).sum();
    let b_down: u64 = srgb_down
        .iter()
        .skip(2)
        .step_by(3)
        .map(|&b| u64::from(b))
        .sum();
    assert!(
        r_down > b_down,
        "downward pitch bend must shift toward warm amber (r={r_down}, b={b_down})"
    );

    // 3. Spring return (0.0): restores exact byte-for-byte baseline without touching knob settings
    let _ = apply_gear_event_to_surface(
        &mut surface,
        GearControlEvent::PitchBend { bipolar: 0.0 },
        t0,
    );
    let rig_back = SceneRigState::from_baseline(&bp, &surface, &res);
    let srgb_back = derive_ceiling_overview_srgb_112(&bp, &surface, &rig_back, &res);
    assert_eq!(srgb_back, srgb_neutral);
    assert!(surface.knobs.iter().all(|k| !k.overridden));

    // 4. club-field vision.light round-trip: Pitch bend alone emits released=false so a peer actually applies bent ceiling,
    // and releasing Pitch back to 0.0 emits released=true so the peer releases back to baseline!
    let mut planner = FieldVisionPlanner::new();
    let _ = planner.diff(&bp, &surface); // seed baseline
    surface.set_pitch_bend(1.0);
    let items_up = planner.diff(&bp, &surface);
    let light_up = items_up
        .iter()
        .find(|i| i.slot == VISION_LIGHT_SLOT)
        .expect("pitch bend must emit vision.light");
    assert_eq!(light_up.value["released"], serde_json::json!(false));
    let mut peer_surface = ControlSurfaceState::new();
    let dir_up = parse_vision_directive(
        VISION_LIGHT_SLOT,
        &serde_json::to_vec(&light_up.value).unwrap(),
    )
    .expect("valid directive");
    assert!(apply_vision_directive(&mut peer_surface, &bp, &dir_up, t0));
    assert!(peer_surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden);

    surface.set_pitch_bend(0.0);
    let items_release = planner.diff(&bp, &surface);
    let light_rel = items_release
        .iter()
        .find(|i| i.slot == VISION_LIGHT_SLOT)
        .expect("pitch release must emit vision.light");
    assert_eq!(light_rel.value["released"], serde_json::json!(true));
    let dir_rel = parse_vision_directive(
        VISION_LIGHT_SLOT,
        &serde_json::to_vec(&light_rel.value).unwrap(),
    )
    .expect("valid release directive");
    assert!(apply_vision_directive(
        &mut peer_surface,
        &bp,
        &dir_rel,
        TimeUs(2_000_000)
    ));
    assert!(!peer_surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden);
}

#[test]
fn minilab_gear_vm_is_reexported_from_lnx_gear_ssot() {
    // Action: mem_1CiU2EBX8fuNAidHsNn31x (Slice 3)
    // クッション① (MiniLabVm / GearControlEvent / MiniLabLedColor / MiniLabEncoderMode / Rgb8) が
    // ローカル重複実装ではなく lnx_gear の正本型そのものであることを TypeId で検証する。
    use std::any::TypeId;

    assert_eq!(
        TypeId::of::<MiniLabVm>(),
        TypeId::of::<lnx_gear::minilab::MiniLabVm>(),
        "night_core::MiniLabVm must re-export lnx_gear::minilab::MiniLabVm"
    );
    assert_eq!(
        TypeId::of::<GearControlEvent>(),
        TypeId::of::<lnx_gear::minilab::GearControlEvent>(),
        "night_core::GearControlEvent must re-export lnx_gear::minilab::GearControlEvent"
    );
    assert_eq!(
        TypeId::of::<MiniLabLedColor>(),
        TypeId::of::<lnx_gear::minilab::MiniLabLedColor>(),
        "night_core::MiniLabLedColor must re-export lnx_gear::minilab::MiniLabLedColor"
    );
    assert_eq!(
        TypeId::of::<night_core::MiniLabEncoderMode>(),
        TypeId::of::<lnx_gear::minilab::MiniLabEncoderMode>(),
        "night_core::MiniLabEncoderMode must re-export lnx_gear::minilab::MiniLabEncoderMode"
    );
    assert_eq!(
        TypeId::of::<Rgb8>(),
        TypeId::of::<lnx_gear::Rgb>(),
        "night_core::Rgb8 must unify with lnx_gear::Rgb"
    );
    assert_eq!(
        TypeId::of::<night_core::minilab_vm::Rgb8>(),
        TypeId::of::<night_core::lpd8_midi::Rgb8>(),
        "minilab_vm::Rgb8 and lpd8_midi::Rgb8 must be the exact same type"
    );
    assert_eq!(
        night_core::encode_minilab_param_get_sysex(0x03, 0x30),
        lnx_gear::minilab::encode_minilab_param_get_sysex(0x03, 0x30)
    );
}
