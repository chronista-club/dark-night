// Action: mem_1CheU7x8uXqDQ31RkyHHeg
// Spec: docs/spec/04-floor-burst-resonance.md (REQ-M2B-001, REQ-M2B-002)

use std::collections::BTreeMap;

use night_core::{
    BurstSlotUpdate, BurstSlotValue, BurstTempo, BurstTimeline, ControlSurfaceState, Lpd8Knob,
    Lpd8Pad, OutboundSurfaceTracker, ResonanceInput, SpaceBlueprint, TimeUs, TimedResonanceBuffer,
    derive_bunker_uniforms,
};
use serde_json::json;

fn encode_test_s24_chunk(
    seq: u64,
    begin_us: i64,
    sample_rate: u32,
    samples_i24: &[i32],
) -> Vec<u8> {
    let channels = 2u8;
    assert_eq!(samples_i24.len() % 2, 0);
    let num_frames = (samples_i24.len() / 2) as u16;
    let mut out = Vec::with_capacity(32 + samples_i24.len() * 3);
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&begin_us.to_le_bytes());
    out.extend_from_slice(&0_i64.to_le_bytes()); // begin_beats
    out.extend_from_slice(&num_frames.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.push(channels);
    out.push(1); // AudioCodec::PcmS24Le = 1
    for &s in samples_i24 {
        let clamped = s.clamp(-8_388_608, 8_388_607);
        let le = clamped.to_le_bytes();
        out.extend_from_slice(&le[0..3]);
    }
    out
}

#[test]
fn req_m2b_001_promotes_timed_signals_at_exact_playhead_and_sanitizes_corrupt_json() {
    let timeline = BurstTimeline {
        tempo: Some(BurstTempo {
            micros_per_beat: 500_000, // 120.0 BPM
        }),
        beat_origin: 0,
        time_origin_us: TimeUs(1_000_000),
    };
    let mut buf = TimedResonanceBuffer::new(timeline, TimeUs(10_000));

    let mut initial_slots = BTreeMap::new();
    initial_slots.insert(
        ".energy".to_string(),
        BurstSlotValue {
            rev: 1,
            at_time_us: TimeUs(1_000_000),
            at_beats: 0,
            value: json!({ "rms": null, "peak": 1.8 }),
        },
    );
    // Future scheduled cue at 1_500_000 us must NOT fire at t = 1_000_000 us!
    let history = vec![BurstSlotUpdate {
        slot: ".cue".to_string(),
        entry: BurstSlotValue {
            rev: 2,
            at_time_us: TimeUs(1_500_000),
            at_beats: 1_000_000,
            value: json!({ "kind": "drop", "label": null }),
        },
    }];
    buf.apply_snapshot(initial_slots, history, TimeUs(10_000));

    // At local_now = 10_000 -> playhead = 1_000_000: null rms -> 0.0, peak 1.8 -> clamped 1.0, cue still pending!
    let r0 = buf.sample_at(TimeUs(10_000));
    assert_eq!(r0.playhead_time_us, TimeUs(1_000_000));
    assert_eq!(r0.energy_rms, 0.0);
    assert!((r0.energy_peak - 1.0).abs() < 1e-9);
    assert!((r0.pulse_bpm.unwrap() - 120.0).abs() < 1e-6);
    assert_eq!(
        r0.cue_kind, None,
        "future scheduled cue must not fire early"
    );

    // Advance 500ms in local monotonic time (local_now = 510_000 -> playhead = 1_500_000): cue fires!
    let r1 = buf.sample_at(TimeUs(510_000));
    assert_eq!(r1.playhead_time_us, TimeUs(1_500_000));
    assert_eq!(r1.cue_kind.as_deref(), Some("drop"));
    assert_eq!(r1.cue_at_time_us, Some(TimeUs(1_500_000)));
    assert!(
        r1.energy_peak < 0.5,
        "stale energy from 500ms ago decays smoothly when silence follows, got {}",
        r1.energy_peak
    );
}

#[test]
fn req_m2b_001_anchors_timeus_and_derives_pcm_energy_fallback_from_raw_audio_chunks() {
    let timeline = BurstTimeline {
        tempo: None, // Free-Time mode (no BPM)
        beat_origin: 0,
        time_origin_us: TimeUs(5_000_000),
    };
    let mut buf = TimedResonanceBuffer::new(timeline, TimeUs(0));

    // Half-scale 24-bit stereo wave (~0.5 amplitude) starting at server TimeUs(8_200_000)
    let half = 4_194_304_i32;
    let raw = encode_test_s24_chunk(1, 8_200_000, 48_000, &[half, -half, half, -half]);
    assert!(buf.ingest_audio_chunk(&raw, TimeUs(100_000)));

    // Truncated / malformed chunk is safely rejected without corrupting anchor
    assert!(!buf.ingest_audio_chunk(&raw[..20], TimeUs(105_000)));

    // 20ms later locally (local_now = 120_000) -> playhead = 8_220_000, PCM fallback provides ~0.5 RMS & Peak!
    let r = buf.sample_at(TimeUs(120_000));
    assert_eq!(r.playhead_time_us, TimeUs(8_220_000));
    assert_eq!(r.pulse_bpm, None, "Free-Time keeps pulse_bpm None");
    assert!((r.energy_rms - 0.5).abs() < 0.02, "rms={}", r.energy_rms);
    assert!((r.energy_peak - 0.5).abs() < 0.02, "peak={}", r.energy_peak);
}

#[test]
fn req_m2b_002_tracks_outbound_camera_lighting_and_eye_contact_cue_diffs() {
    let kdl = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl"),
    )
    .expect("read bunker.kdl");
    let blueprint = SpaceBlueprint::parse_kdl(&kdl).expect("parse bunker.kdl");
    let mut surface = ControlSurfaceState::new();
    let mut tracker = OutboundSurfaceTracker::new();

    // Initial baseline sync emits camerarig
    let init_items = tracker.diff(&blueprint, &surface);
    assert!(init_items.iter().any(|i| i.slot == "camera" && i.immediate));

    // No change -> empty diff (zero network spam!)
    assert!(tracker.diff(&blueprint, &surface).is_empty());

    // Switch camera to slot 2 ("low-grid") + hit P7 SendCue + turn K1 CeilingIntensity
    surface.hit_pad(Lpd8Pad::Camera2, TimeUs(200_000));
    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(200_000));
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.92);

    let items = tracker.diff(&blueprint, &surface);
    let cam = items
        .iter()
        .find(|i| i.slot == "camera")
        .expect("camera diff");
    assert!(cam.immediate);
    assert_eq!(cam.value["rig"], "low-grid");

    let cue = items.iter().find(|i| i.slot == ".cue").expect(".cue diff");
    assert!(cue.immediate);
    assert_eq!(cue.value["kind"], "drop");
    assert_eq!(cue.value["label"], "dark-night");

    let ceiling = items
        .iter()
        .find(|i| i.slot == "ceiling")
        .expect("ceiling diff");
    assert!(!ceiling.immediate, "continuous knob slot is coalesced");
    assert!(ceiling.value["intensity"].as_f64().unwrap() > 1.0);

    // Hitting P8 (ReleaseOverrides) emits a release payload without `intensity` so floor-burst returns to passive resonance
    surface.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(300_000));
    let rel_items = tracker.diff(&blueprint, &surface);
    let rel_ceiling = rel_items
        .iter()
        .find(|i| i.slot == "ceiling")
        .expect("ceiling release diff");
    assert_eq!(rel_ceiling.value["released"], true);
    assert!(rel_ceiling.value.get("intensity").is_none());

    // Seeding with_cue_baseline on late Join / reconnect must NOT replay historical emitted_cue_count
    let mut reconnect_tracker =
        OutboundSurfaceTracker::with_cue_baseline(surface.emitted_cue_count);
    let reconnect_init = reconnect_tracker.diff(&blueprint, &surface);
    assert!(
        reconnect_init.iter().all(|i| i.slot != ".cue"),
        "historical cues before join/reconnect must not re-fire"
    );
    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(400_000));
    let post_reconnect = reconnect_tracker.diff(&blueprint, &surface);
    assert!(post_reconnect.iter().any(|i| i.slot == ".cue"));

    // Clock-epoch rewind (e.g., disconnecting from floor-burst high TimeUs back to local TimeUs)
    // must expire Flash and ReleaseOverrides instead of freezing at age = 0.0!
    let mut flashed = ControlSurfaceState::new();
    flashed.hit_pad(Lpd8Pad::Flash, TimeUs(50_000_000_000));
    flashed.turn_knob(Lpd8Knob::CeilingIntensity, 1.0);
    flashed.hit_pad(Lpd8Pad::ReleaseOverrides, TimeUs(50_000_000_000));

    let normal = ControlSurfaceState::new();
    let rewound_res = ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(500_000), // < 50_000_000_000!
        ..Default::default()
    };
    let u_rewound = derive_bunker_uniforms(&blueprint, &flashed, &rewound_res, 16.0 / 9.0);
    let u_normal = derive_bunker_uniforms(&blueprint, &normal, &rewound_res, 16.0 / 9.0);
    assert_eq!(
        u_rewound.light_controls, u_normal.light_controls,
        "negative age after clock rewind must not freeze Flash or ReleaseOverrides"
    );
}

#[test]
fn sec_f16_rejects_extreme_timeus_clock_poisoning_seq_rewind_and_caps_cue_kind() {
    // Action: mem_1CiUUHMrLzdykKhENDyDdy (Audit F-16)
    let timeline = BurstTimeline {
        tempo: None,
        beat_origin: 0,
        time_origin_us: TimeUs(1_000_000),
    };
    let mut buf = TimedResonanceBuffer::new(timeline, TimeUs(10_000));

    // 1. Extreme TimeUs(i64::MAX / i64::MIN) in Free-Time .energy/.pulse AND .timeline must NOT poison playhead_at or timeline_rev
    buf.schedule_update(
        BurstSlotUpdate {
            slot: ".timeline".to_string(),
            entry: BurstSlotValue {
                rev: 99,
                at_time_us: TimeUs(i64::MAX),
                at_beats: 0,
                value: json!({ "tempo": null, "beat_origin": 0, "time_origin_us": 9_000_000 }),
            },
        },
        TimeUs(15_000),
    );
    assert_eq!(
        buf.sample_at(TimeUs(15_000)).time_origin_us,
        TimeUs(1_000_000),
        ".timeline update with extreme entry.at_time_us must be rejected without updating timeline"
    );

    buf.schedule_update(
        BurstSlotUpdate {
            slot: ".energy".to_string(),
            entry: BurstSlotValue {
                rev: 1,
                at_time_us: TimeUs(i64::MAX),
                at_beats: 0,
                value: json!({ "rms": 0.9, "peak": 1.0 }),
            },
        },
        TimeUs(20_000),
    );
    let r_after_max = buf.sample_at(TimeUs(20_000));
    assert_eq!(
        r_after_max.playhead_time_us,
        TimeUs(1_010_000),
        "TimeUs(i64::MAX) must be rejected without poisoning server_anchor_us"
    );

    // Even at the exact MAX_VALID_TIME_US (i64::MAX / 2) boundary, a Free-Time .energy jump must NOT freeze playhead_at
    buf.schedule_update(
        BurstSlotUpdate {
            slot: ".energy".to_string(),
            entry: BurstSlotValue {
                rev: 2,
                at_time_us: TimeUs(i64::MAX / 2),
                at_beats: 0,
                value: json!({ "rms": 0.9, "peak": 1.0 }),
            },
        },
        TimeUs(25_000),
    );
    assert_eq!(
        buf.playhead_at(TimeUs(25_000)),
        TimeUs(1_015_000),
        "TimeUs(i64::MAX / 2) Free-Time jump must not clamp-freeze playhead_at"
    );

    // 2. Valid audio chunk seq=10 anchors playhead; stale seq=9 with huge gap or extreme begin_time_us must NOT re-anchor
    let valid_chunk = encode_test_s24_chunk(10, 5_000_000, 48_000, &[1_000_000, -1_000_000]);
    assert!(buf.ingest_audio_chunk(&valid_chunk, TimeUs(30_000)));
    assert_eq!(buf.playhead_at(TimeUs(30_000)), TimeUs(5_000_000));

    let stale_rewind_chunk = encode_test_s24_chunk(9, 25_000_000, 48_000, &[1_000_000, -1_000_000]);
    assert!(!buf.ingest_audio_chunk(&stale_rewind_chunk, TimeUs(35_000)));
    assert_eq!(
        buf.playhead_at(TimeUs(35_000)),
        TimeUs(5_005_000),
        "stale audio chunk (seq <= prev_seq) must not re-anchor playhead even when gap > 1s"
    );

    let extreme_chunk = encode_test_s24_chunk(11, i64::MAX, 48_000, &[1_000_000, -1_000_000]);
    assert!(!buf.ingest_audio_chunk(&extreme_chunk, TimeUs(40_000)));
    assert_eq!(buf.playhead_at(TimeUs(40_000)), TimeUs(5_010_000));

    // 3. Overlong .cue kind (> 64B) and unknown Audience presence.<sub>.* slots must be ignored
    for i in 0..500 {
        buf.schedule_update(
            BurstSlotUpdate {
                slot: format!("presence.guest.{i}"),
                entry: BurstSlotValue {
                    rev: 1,
                    at_time_us: TimeUs(5_010_000),
                    at_beats: 0,
                    value: json!({ "blob": "x".repeat(512) }),
                },
            },
            TimeUs(40_000),
        );
    }
    buf.schedule_update(
        BurstSlotUpdate {
            slot: ".cue".to_string(),
            entry: BurstSlotValue {
                rev: 2,
                at_time_us: TimeUs(5_010_000),
                at_beats: 0,
                value: json!({ "kind": "A".repeat(256) }),
            },
        },
        TimeUs(40_000),
    );
    let r_capped = buf.sample_at(TimeUs(40_000));
    assert_eq!(
        r_capped.cue_kind, None,
        "overlong >64B .cue kind must be rejected"
    );
}
