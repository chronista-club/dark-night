// Action: mem_1Ci8fp9GP8m7ArbhDKgPJd (Epic: mem_1Ci8fi2Qxccmv5pxCt61hn)
// Spec: docs/spec/11-club-field-resonance.md (REQ-FLD-001, REQ-FLD-002)

use night_core::{
    AppLocale, CUE_SLOT, ClubFieldTarget, ControlSurfaceState, ENERGY_SLOT, FieldHudStatus,
    FieldResonanceBuffer, FieldTargetError, HudSnapshot, LADYLAND_TRACKS_SLOT,
    LadylandTrackSummary, LiveResonanceSources, Lpd8Knob, Lpd8Pad, OutboundSurfaceTracker,
    PULSE_SLOT, ResonanceInput, ResonanceSource, SpaceBlueprint, TimeUs,
    format_localized_hud_title, format_localized_hud_title_with_field,
    resolve_effective_resonance_with_field,
};
use serde_json::json;

fn bytes(v: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&v).unwrap()
}

// ───────────────────────── REQ-FLD-001: 正規アドレス ─────────────────────────

#[test]
fn req_fld_001_parses_two_canonical_address_forms_and_defaults_to_studio() {
    let studio = ClubFieldTarget::default_studio();
    assert_eq!(studio.owner, "");
    assert_eq!(studio.name, "studio");
    assert_eq!(studio.canonical(), "#studio");
    assert_eq!(studio.to_string(), "#studio");

    let short = ClubFieldTarget::parse("#studio").unwrap();
    assert_eq!(short, studio);

    let owned: ClubFieldTarget = "@anycreative#anycreative-hq".parse().unwrap();
    assert_eq!(owned.owner, "anycreative");
    assert_eq!(owned.name, "anycreative-hq");
    assert_eq!(owned.canonical(), "@anycreative#anycreative-hq");

    // canonical() は parse の逆写像
    for raw in ["#studio", "@anycreative#anycreative-hq", "#a", "@o#n"] {
        assert_eq!(ClubFieldTarget::parse(raw).unwrap().canonical(), raw);
    }
}

#[test]
fn req_fld_001_rejects_malformed_addresses() {
    let cases = [
        ("", FieldTargetError::Empty),
        ("# studio", FieldTargetError::Whitespace),
        (" #studio", FieldTargetError::Whitespace),
        ("@any creative#hq", FieldTargetError::Whitespace),
        ("studio", FieldTargetError::MissingHash),
        ("@anycreative", FieldTargetError::MissingHash),
        ("#stu#dio", FieldTargetError::MultipleHash),
        ("@a#b#c", FieldTargetError::MultipleHash),
        ("#", FieldTargetError::EmptyName),
        ("@anycreative#", FieldTargetError::EmptyName),
        ("#stu@dio", FieldTargetError::AtInName),
        ("anycreative#hq", FieldTargetError::OwnerMissingAt),
        ("@#studio", FieldTargetError::EmptyOwner),
        ("@@x#studio", FieldTargetError::InvalidOwner),
        ("@local", FieldTargetError::MissingHash),
    ];
    for (raw, expected) in cases {
        assert_eq!(
            ClubFieldTarget::parse(raw),
            Err(expected.clone()),
            "input {raw:?} must be rejected as {expected:?}"
        );
    }
}

// ───────────────────── REQ-FLD-002: slot → ResonanceInput ─────────────────────

#[test]
fn req_fld_002_snapshot_records_stale_cue_baseline_without_firing() {
    let mut buf = FieldResonanceBuffer::new();
    assert!(!buf.has_musical_signal(), "空の Field では信号なし");

    // 10 分前に置かれた古い .cue だけが残っている Field に入場
    buf.apply_snapshot_slots(
        vec![(
            CUE_SLOT.to_string(),
            4,
            bytes(json!({"seq": 9, "kind": "blackout", "label": "ladyland"})),
        )],
        TimeUs(600_000_000),
    );
    let r = buf.sample_at(TimeUs(600_010_000));
    assert_eq!(r.cue_kind, None, "初期 snapshot の過去 .cue は発火しない");
    assert_eq!(r.cue_at_time_us, None);
    assert!(
        !buf.has_musical_signal(),
        "古い .cue だけでは音楽信号ありとみなさない"
    );

    // 同じ rev の再配送は無視
    assert!(!buf.apply_slot_update(
        CUE_SLOT,
        4,
        &bytes(json!({"seq": 9, "kind": "blackout", "label": "ladyland"})),
        TimeUs(600_020_000),
    ));
    assert_eq!(buf.sample_at(TimeUs(600_030_000)).cue_kind, None);

    // ライブ更新（rev > baseline）で初めて発火する
    assert!(buf.apply_slot_update(
        CUE_SLOT,
        5,
        &bytes(json!({"seq": 10, "kind": "drop", "label": "ladyland"})),
        TimeUs(600_040_000),
    ));
    let live = buf.sample_at(TimeUs(600_050_000));
    assert_eq!(live.cue_kind.as_deref(), Some("drop"));
    assert_eq!(live.cue_at_time_us, Some(TimeUs(600_040_000)));
    assert!(buf.has_musical_signal());
}

#[test]
fn req_fld_002_live_cue_ignores_invalid_json_and_own_dark_night_echo() {
    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(Vec::new(), TimeUs(0));

    assert!(!buf.apply_slot_update(CUE_SLOT, 1, b"{not json", TimeUs(1_000)));
    assert_eq!(buf.sample_at(TimeUs(2_000)).cue_kind, None);

    // DarkNight 自身が Set した .cue の echo は自分を光らせ直さない
    assert!(!buf.apply_slot_update(
        CUE_SLOT,
        2,
        &bytes(json!({"seq": 1, "kind": "drop", "label": "dark-night"})),
        TimeUs(3_000),
    ));
    assert_eq!(buf.sample_at(TimeUs(4_000)).cue_kind, None);
    assert!(!buf.has_musical_signal());

    // seq 欠落・label null でも kind があれば受理
    assert!(buf.apply_slot_update(
        CUE_SLOT,
        3,
        &bytes(json!({"kind": "break", "label": null})),
        TimeUs(5_000),
    ));
    assert_eq!(
        buf.sample_at(TimeUs(6_000)).cue_kind.as_deref(),
        Some("break")
    );
}

#[test]
fn req_fld_002_energy_is_clamped_nan_safe_rev_monotonic_and_held_without_decay() {
    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(
        vec![(
            ENERGY_SLOT.to_string(),
            3,
            bytes(json!({
                "rms": 0.58, "peak": 0.84, "selected_track": 2,
                "active_tracks": [{"track": 2, "name": "Bass", "level": 0.84, "color": "#FF0000"}]
            })),
        )],
        TimeUs(1_000_000),
    );
    assert!(buf.has_musical_signal());
    let r = buf.sample_at(TimeUs(1_000_000));
    assert!((r.energy_rms - 0.58).abs() < 1e-9);
    assert!((r.energy_peak - 0.84).abs() < 1e-9);

    // 10 秒後でも減衰しない（Ladyland は変動駆動で、減衰はあちらが送る）
    let held = buf.sample_at(TimeUs(11_000_000));
    assert!((held.energy_rms - 0.58).abs() < 1e-9);
    assert!((held.energy_peak - 0.84).abs() < 1e-9);

    // 古い rev は拒否
    assert!(!buf.apply_slot_update(
        ENERGY_SLOT,
        2,
        &bytes(json!({"rms": 0.1, "peak": 0.1})),
        TimeUs(11_100_000),
    ));
    assert!((buf.sample_at(TimeUs(11_200_000)).energy_rms - 0.58).abs() < 1e-9);

    // クランプ
    assert!(buf.apply_slot_update(
        ENERGY_SLOT,
        4,
        &bytes(json!({"rms": 3.5, "peak": -2.0})),
        TimeUs(11_300_000),
    ));
    let clamped = buf.sample_at(TimeUs(11_400_000));
    assert_eq!(clamped.energy_rms, 1.0);
    assert_eq!(clamped.energy_peak, 0.0);

    // null は 0.0（NaN を JSON で送れないため null が代役）
    assert!(buf.apply_slot_update(
        ENERGY_SLOT,
        5,
        &bytes(json!({"rms": null, "peak": 0.5})),
        TimeUs(11_500_000),
    ));
    let nulls = buf.sample_at(TimeUs(11_600_000));
    assert_eq!(nulls.energy_rms, 0.0);
    assert!((nulls.energy_peak - 0.5).abs() < 1e-9);
    assert!(nulls.energy_rms.is_finite() && nulls.energy_peak.is_finite());
}

#[test]
fn req_fld_002_tracks_summary_and_energy_fallback_when_energy_slot_absent() {
    let payload = bytes(json!([
        {"id": 1, "name": "Kick", "color": "#FF8800", "selected": false, "level": 0.6},
        {"id": 2, "name": "Bass", "color": null, "selected": true, "level": 0.8},
        {"id": 3, "name": "Pad", "color": "#00FFAA", "selected": false, "level": 0.0}
    ]));
    let summary = LadylandTrackSummary::parse(&payload).expect("tracks parse");
    assert_eq!(summary.track_count, 3);
    assert_eq!(summary.selected_track, Some(2));
    assert!((summary.max_level - 0.8).abs() < 1e-9);
    let expected_rms = ((0.36 + 0.64 + 0.0) / 3.0_f64).sqrt();
    assert!((summary.rms_level - expected_rms).abs() < 1e-9);

    assert!(LadylandTrackSummary::parse(b"[{\"id\": \"bad\"}]").is_none());
    let empty = LadylandTrackSummary::parse(b"[]").unwrap();
    assert_eq!(empty.track_count, 0);
    assert_eq!(empty.max_level, 0.0);
    assert_eq!(empty.rms_level, 0.0);

    // NaN 相当（範囲外）レベルもクランプ
    let wild = LadylandTrackSummary::parse(&bytes(json!([
        {"id": 1, "name": "x", "color": null, "selected": false, "level": 7.0}
    ])))
    .unwrap();
    assert_eq!(wild.max_level, 1.0);

    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(
        vec![(LADYLAND_TRACKS_SLOT.to_string(), 1, payload)],
        TimeUs(0),
    );
    assert!(buf.has_musical_signal());
    assert_eq!(buf.track_summary().map(|s| s.track_count), Some(3));
    let r = buf.sample_at(TimeUs(10_000));
    assert!((r.energy_peak - 0.8).abs() < 1e-9);
    assert!((r.energy_rms - expected_rms).abs() < 1e-9);

    // .energy が来たらそちらが優先
    assert!(buf.apply_slot_update(
        ENERGY_SLOT,
        1,
        &bytes(json!({"rms": 0.2, "peak": 0.3})),
        TimeUs(20_000),
    ));
    let r2 = buf.sample_at(TimeUs(30_000));
    assert!((r2.energy_rms - 0.2).abs() < 1e-9);
    assert!((r2.energy_peak - 0.3).abs() < 1e-9);
}

#[test]
fn req_fld_002_pulse_parses_bpm_safely() {
    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(
        vec![(
            PULSE_SLOT.to_string(),
            1,
            bytes(json!({"bpm": 126.0, "playing": false, "story_beat": null})),
        )],
        TimeUs(5_000_000),
    );
    assert!(buf.has_musical_signal());
    let r = buf.sample_at(TimeUs(5_000_000));
    assert_eq!(r.pulse_bpm, Some(126.0));
    assert_eq!(r.time_origin_us, TimeUs(0), "停止中は位相ロックしない");
    assert_eq!(r.playhead_time_us, TimeUs(5_000_000));

    for (rev, bad) in [(2, json!(0.5)), (3, json!(1_500.0)), (4, json!(null))] {
        assert!(buf.apply_slot_update(
            PULSE_SLOT,
            rev,
            &bytes(json!({"bpm": bad, "playing": true, "story_beat": 1.0})),
            TimeUs(6_000_000),
        ));
        let r = buf.sample_at(TimeUs(6_000_000));
        assert_eq!(r.pulse_bpm, None, "bpm {bad} は無効");
        assert_eq!(r.time_origin_us, TimeUs(0), "bpm 無効なら位相ロックしない");
    }
}

#[test]
fn req_fld_002_playhead_is_local_clock_and_story_beat_phase_locks_with_jitter_tolerance() {
    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(Vec::new(), TimeUs(0));

    // 120 BPM、beat 8.0 を t=10s に受信 → 起点は 10s - 4s = 6s
    assert!(buf.apply_slot_update(
        PULSE_SLOT,
        1,
        &bytes(json!({"bpm": 120.0, "playing": true, "story_beat": 8.0})),
        TimeUs(10_000_000),
    ));
    let origin = buf.sample_at(TimeUs(10_000_000)).time_origin_us;
    assert_eq!(origin, TimeUs(6_000_000));

    // 120fps で 1 秒サンプル: playhead は local_now と同一、単調で滑らか、起点は不変
    let frame_us = 8_333_i64;
    let mut prev = TimeUs(i64::MIN);
    for i in 0..120 {
        let now = TimeUs(10_000_000 + i * frame_us);
        let r = buf.sample_at(now);
        assert_eq!(r.playhead_time_us, now, "playhead は local_now と同一時計");
        assert!(r.playhead_time_us > prev);
        assert_eq!(r.time_origin_us, origin);
        prev = r.playhead_time_us;

        // 100ms ごとのポーリング更新（±10ms ジッタ付き）では再アンカーしない
        if i % 12 == 11 {
            let jitter_us = if i % 24 == 11 { 10_000 } else { -10_000 };
            let true_beats = (now.0 - origin.0) as f64 / 500_000.0;
            let reported = true_beats + (jitter_us as f64) / 500_000.0;
            buf.apply_slot_update(
                PULSE_SLOT,
                2 + i as u64,
                &bytes(json!({"bpm": 120.0, "playing": true, "story_beat": reported})),
                now,
            );
            assert_eq!(
                buf.sample_at(now).time_origin_us,
                origin,
                "25ms 以下のジッタで再アンカーしない"
            );
        }
    }

    // シーク（beat が 4 拍 = 2s 飛ぶ）で再アンカー
    let t = TimeUs(12_000_000);
    let seek_beats = (t.0 - origin.0) as f64 / 500_000.0 + 4.0;
    buf.apply_slot_update(
        PULSE_SLOT,
        500,
        &bytes(json!({"bpm": 120.0, "playing": true, "story_beat": seek_beats})),
        t,
    );
    assert_eq!(
        buf.sample_at(t).time_origin_us,
        TimeUs(origin.0 - 2_000_000)
    );

    // BPM 変化で再アンカー（微小差でも）
    buf.apply_slot_update(
        PULSE_SLOT,
        501,
        &bytes(json!({"bpm": 130.0, "playing": true, "story_beat": 16.0})),
        TimeUs(20_000_000),
    );
    let expected = 20_000_000 - (16.0_f64 * 60_000_000.0 / 130.0).round() as i64;
    assert_eq!(
        buf.sample_at(TimeUs(20_000_000)).time_origin_us,
        TimeUs(expected)
    );

    // 停止で起点は 0 に戻る
    buf.apply_slot_update(
        PULSE_SLOT,
        502,
        &bytes(json!({"bpm": 130.0, "playing": false, "story_beat": 16.5})),
        TimeUs(21_000_000),
    );
    assert_eq!(buf.sample_at(TimeUs(21_000_000)).time_origin_us, TimeUs(0));

    // 再生再開は遷移として必ず再アンカー
    buf.apply_slot_update(
        PULSE_SLOT,
        503,
        &bytes(json!({"bpm": 130.0, "playing": true, "story_beat": 0.0})),
        TimeUs(22_000_000),
    );
    assert_eq!(
        buf.sample_at(TimeUs(22_000_000)).time_origin_us,
        TimeUs(22_000_000)
    );
}

#[test]
fn req_fld_002_unknown_slots_do_not_count_as_signal() {
    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(
        vec![
            ("camera".to_string(), 1, bytes(json!({"rig": "wide"}))),
            ("ceiling".to_string(), 1, bytes(json!({"released": true}))),
        ],
        TimeUs(0),
    );
    assert!(!buf.has_musical_signal());
    assert!(!buf.apply_slot_update("floor", 2, &bytes(json!({})), TimeUs(1)));
    let r = buf.sample_at(TimeUs(42));
    assert_eq!(r.playhead_time_us, TimeUs(42));
    assert_eq!(r.energy_rms, 0.0);
    assert_eq!(r.pulse_bpm, None);
}

// ───────────────────── REQ-FLD-002: 優先調停と HUD ─────────────────────

fn live(rms: f64, bpm: f64) -> ResonanceInput {
    ResonanceInput {
        time_origin_us: TimeUs(0),
        playhead_time_us: TimeUs(1_000_000),
        energy_rms: rms,
        energy_peak: rms,
        pulse_bpm: Some(bpm),
        cue_kind: None,
        cue_at_time_us: None,
    }
}

#[test]
fn req_fld_002_arbitrates_floor_burst_over_field_over_demo_over_standby() {
    let burst = live(0.9, 132.0);
    let field = live(0.5, 126.0);
    let base = LiveResonanceSources {
        burst_connected: true,
        burst_disabled: false,
        burst: &burst,
        field_connected: true,
        field_disabled: false,
        field_has_signal: true,
        field: &field,
        demo_enabled: true,
    };
    let playhead = TimeUs(16_000_000);

    assert_eq!(base.active_source(), ResonanceSource::FloorBurst);
    assert_eq!(
        resolve_effective_resonance_with_field(&base, playhead, 16.0, 32.0),
        burst
    );

    let no_burst = LiveResonanceSources {
        burst_connected: false,
        ..base
    };
    assert_eq!(no_burst.active_source(), ResonanceSource::ClubField);
    assert_eq!(
        resolve_effective_resonance_with_field(&no_burst, playhead, 16.0, 32.0),
        field
    );

    let burst_disabled = LiveResonanceSources {
        burst_disabled: true,
        ..base
    };
    assert_eq!(burst_disabled.active_source(), ResonanceSource::ClubField);

    // 空 Field（信号なし）は Demo に譲る
    let empty_field = LiveResonanceSources {
        field_has_signal: false,
        ..no_burst
    };
    assert_eq!(empty_field.active_source(), ResonanceSource::Demo);
    let demo = resolve_effective_resonance_with_field(&empty_field, playhead, 16.0, 32.0);
    assert_eq!(demo.pulse_bpm, Some(124.0));

    let field_off = LiveResonanceSources {
        field_disabled: true,
        ..no_burst
    };
    assert_eq!(field_off.active_source(), ResonanceSource::Demo);

    let field_gone = LiveResonanceSources {
        field_connected: false,
        ..no_burst
    };
    assert_eq!(field_gone.active_source(), ResonanceSource::Demo);

    let quiet = LiveResonanceSources {
        demo_enabled: false,
        ..empty_field
    };
    assert_eq!(quiet.active_source(), ResonanceSource::Standby);
    let standby = resolve_effective_resonance_with_field(&quiet, playhead, 16.0, 32.0);
    assert_eq!(standby.energy_rms, 0.0);
    assert_eq!(standby.pulse_bpm, None);
    assert_eq!(standby.playhead_time_us, playhead);
}

fn hud(burst_connected: bool, demo_active: bool) -> HudSnapshot<'static> {
    HudSnapshot {
        lpd8_connected: false,
        burst_connected,
        burst_disabled: false,
        demo_active,
        pattern_name: "05_ember_awakening",
        has_pattern_error: false,
        story_badge: "",
        camera_id: "wide",
        main_pct: 72,
        density_pct: 50,
        accent_pct: 38,
        floor_pct: 64,
        blackout: false,
    }
}

#[test]
fn req_fld_002_hud_shows_field_badge_by_priority() {
    let studio = FieldHudStatus {
        canonical: "#studio",
        has_signal: true,
    };

    // FloorBurst が最優先
    let t = format_localized_hud_title_with_field(AppLocale::En, &hud(true, false), Some(studio));
    assert!(
        t.contains("FloorBurst:LIVE") && !t.contains("Field:"),
        "{t}"
    );

    // Field 接続＋信号あり
    let t = format_localized_hud_title_with_field(AppLocale::En, &hud(false, false), Some(studio));
    assert!(t.contains("| Field:#studio]"), "{t}");

    let hq = FieldHudStatus {
        canonical: "@anycreative#hq",
        has_signal: true,
    };
    let t = format_localized_hud_title_with_field(AppLocale::De, &hud(false, false), Some(hq));
    assert!(t.contains("Field:@anycreative#hq"), "{t}");

    // 空 Field + Demo
    let idle = FieldHudStatus {
        canonical: "#studio",
        has_signal: false,
    };
    let t = format_localized_hud_title_with_field(AppLocale::En, &hud(false, true), Some(idle));
    assert!(t.contains("Field:#studio+Demo:124BPM"), "{t}");
    let t = format_localized_hud_title_with_field(AppLocale::Ja, &hud(false, true), Some(idle));
    assert!(t.contains("Field:#studio+デモ:124BPM"), "{t}");

    // Field 未接続は従来表示と完全一致
    for locale in AppLocale::ALL {
        for (b, d) in [(false, true), (false, false), (true, false)] {
            assert_eq!(
                format_localized_hud_title_with_field(locale, &hud(b, d), None),
                format_localized_hud_title(locale, &hud(b, d))
            );
        }
    }
}

// ───────────────────── OutboundSurfaceTracker の seq 付き .cue ─────────────────────

#[test]
fn req_fld_002_outbound_cue_carries_seq_for_ladyland_compatibility() {
    let kdl = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl"),
    )
    .expect("read bunker.kdl");
    let blueprint = SpaceBlueprint::parse_kdl(&kdl).expect("parse bunker.kdl");
    let mut surface = ControlSurfaceState::new();
    let mut tracker = OutboundSurfaceTracker::new();
    let _ = tracker.diff(&blueprint, &surface);

    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(100_000));
    let items = tracker.diff(&blueprint, &surface);
    let cue = items.iter().find(|i| i.slot == CUE_SLOT).expect(".cue");
    assert_eq!(
        cue.value,
        json!({"seq": surface.emitted_cue_count, "kind": "drop", "label": "dark-night"})
    );
    assert_eq!(cue.value["seq"], 1);

    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(200_000));
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.5);
    let items = tracker.diff(&blueprint, &surface);
    let cue = items.iter().find(|i| i.slot == CUE_SLOT).expect(".cue");
    assert_eq!(cue.value["seq"], 2);
}
