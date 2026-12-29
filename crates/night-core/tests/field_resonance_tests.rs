// Action: mem_1CiCXmYmkiPEX9Fz33J2Vw (SSOT Direct Cutover: mem_1CiBoJfWAz2HpqqSsT4zsL)
// Spec: docs/spec/11-club-field-resonance.md (REQ-FLD-001, REQ-FLD-002, REQ-FLD-003)

use night_core::{
    AppLocale, CUE_SLOT, ClubFieldTarget, ControlSurfaceState, ENERGY_SLOT, FieldHudStatus,
    FieldResonanceBuffer, FieldTargetError, FieldVisionDirective, FieldVisionPlanner, HudSnapshot,
    ListedFieldEntry, LiveResonanceSources, Lpd8Knob, Lpd8Pad, OutboundSurfaceTracker,
    PRESENCE_LIST_METHOD, PULSE_SLOT, ResonanceInput, ResonanceSource, SOUND_BASS_SLOT,
    SOUND_DRUMS_SLOT, SOUND_GUITAR_SLOT, SOUND_KBD_SLOT, SoundStemKind, SpaceBlueprint, TimeUs,
    VISION_CAMERA_SLOT, VISION_LIGHT_SLOT, apply_vision_directive, camera_index_to_vision_rig,
    evaluate_space, format_localized_hud_title, format_localized_hud_title_with_field,
    parse_and_select_listed_field, parse_vision_directive, resolve_effective_resonance_with_field,
    select_preferred_listed_field, vision_rig_to_camera_index,
};
use serde_json::json;

fn bytes(v: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&v).unwrap()
}

fn bunker() -> SpaceBlueprint {
    let kdl = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl"),
    )
    .expect("read bunker.kdl");
    SpaceBlueprint::parse_kdl(&kdl).expect("parse bunker.kdl")
}

// ───────────────────────── REQ-FLD-001: 正規アドレス (~<name> / @<owner>~<name>) ─────────────────────────

#[test]
fn req_fld_001_parses_two_canonical_tilde_forms_normalizes_fullwidth_and_defaults_to_hq() {
    let hq = ClubFieldTarget::default_hq();
    assert_eq!(hq.owner, "");
    assert_eq!(hq.name, "hq");
    assert_eq!(hq.canonical(), "~hq");
    assert_eq!(hq.to_string(), "~hq");
    assert_eq!(ClubFieldTarget::default(), hq);

    let short = ClubFieldTarget::parse("~hq").unwrap();
    assert_eq!(short, hq);

    // 全角チルダ 〜 (U+301C) / ～ (U+FF5E) は半角 ~ に正規化して読む
    assert_eq!(ClubFieldTarget::parse("〜hq").unwrap().canonical(), "~hq");
    assert_eq!(ClubFieldTarget::parse("～hq").unwrap().canonical(), "~hq");
    assert_eq!(
        ClubFieldTarget::parse("@anycreative〜hq")
            .unwrap()
            .canonical(),
        "@anycreative~hq"
    );
    assert_eq!(
        ClubFieldTarget::parse("@anycreative～hq")
            .unwrap()
            .canonical(),
        "@anycreative~hq"
    );

    let owned: ClubFieldTarget = "@anycreative~anycreative-hq".parse().unwrap();
    assert_eq!(owned.owner, "anycreative");
    assert_eq!(owned.name, "anycreative-hq");
    assert_eq!(owned.canonical(), "@anycreative~anycreative-hq");

    for raw in [
        "~hq",
        "~studio",
        "@anycreative~anycreative-hq",
        "@mito-mba.local~studio",
        "@world~field",
    ] {
        assert_eq!(ClubFieldTarget::parse(raw).unwrap().canonical(), raw);
    }
}

#[test]
fn req_fld_001_rejects_room_hash_and_malformed_addresses() {
    let cases = [
        ("", FieldTargetError::Empty),
        ("~ studio", FieldTargetError::Whitespace),
        (" ~hq", FieldTargetError::Whitespace),
        ("@any creative~hq", FieldTargetError::Whitespace),
        ("#hq", FieldTargetError::RoomHash),
        ("#studio", FieldTargetError::RoomHash),
        ("@anycreative#hq", FieldTargetError::RoomHash),
        ("~st#udio", FieldTargetError::RoomHash),
        ("studio", FieldTargetError::MissingTilde),
        ("@anycreative", FieldTargetError::MissingTilde),
        ("@local", FieldTargetError::MissingTilde),
        ("~stu~dio", FieldTargetError::MultipleTilde),
        ("〜stu～dio", FieldTargetError::MultipleTilde),
        ("@a~b~c", FieldTargetError::MultipleTilde),
        ("~", FieldTargetError::EmptyName),
        ("〜", FieldTargetError::EmptyName),
        ("@anycreative~", FieldTargetError::EmptyName),
        ("~stu@dio", FieldTargetError::AtInName),
        ("anycreative~hq", FieldTargetError::OwnerMissingAt),
        ("@~studio", FieldTargetError::EmptyOwner),
        ("@@x~studio", FieldTargetError::InvalidOwner),
    ];
    for (raw, expected) in cases {
        assert_eq!(
            ClubFieldTarget::parse(raw),
            Err(expected.clone()),
            "input {raw:?} must be rejected as {expected:?}"
        );
    }
    let room_err = ClubFieldTarget::parse("#hq").unwrap_err().to_string();
    assert!(room_err.contains("Room"), "{room_err}");
}

#[test]
fn req_fld_001_selects_preferred_listed_field_local_owner_first_then_first_valid() {
    assert_eq!(PRESENCE_LIST_METHOD, "List");

    // owner == "" (~hq) が先頭以外にあってもローカル手元 Field を最優先する
    let picked = parse_and_select_listed_field(&bytes(json!({
        "fields": [
            { "owner": "anycreative", "name": "shared" },
            { "owner": "", "name": "hq" },
            { "owner": "", "name": "second-local" }
        ]
    })));
    assert_eq!(picked, Some(ClubFieldTarget::parse("~hq").unwrap()));

    // owner == "" が無ければ最初の有効な fields[0] を選ぶ（空白・#・~ を含む不正エントリはスキップ）
    let fallback_owned = select_preferred_listed_field(&[
        ListedFieldEntry {
            owner: String::new(),
            name: "bad name".to_string(),
        },
        ListedFieldEntry {
            owner: String::new(),
            name: "room#bad".to_string(),
        },
        ListedFieldEntry {
            owner: String::new(),
            name: "dup〜bad".to_string(),
        },
        ListedFieldEntry {
            owner: "anycreative".to_string(),
            name: "hq".to_string(),
        },
        ListedFieldEntry {
            owner: "world".to_string(),
            name: "field".to_string(),
        },
    ]);
    assert_eq!(
        fallback_owned,
        Some(ClubFieldTarget::parse("@anycreative~hq").unwrap())
    );

    // 空リストや壊れた JSON は None（呼び出し側で ~hq フォールバック）
    assert_eq!(
        parse_and_select_listed_field(&bytes(json!({ "fields": [] }))),
        None
    );
    assert_eq!(parse_and_select_listed_field(b"not-json"), None);
}

// ───────────── REQ-FLD-002: 4 パートステム (sound.*) / Pulse / Cue ─────────────

#[test]
fn req_fld_002_four_part_sound_stems_synthesize_rms_peak_honor_mute_and_reject_legacy_slots() {
    assert_eq!(SoundStemKind::Guitar.slot_name(), SOUND_GUITAR_SLOT);
    assert_eq!(SoundStemKind::Bass.slot_name(), SOUND_BASS_SLOT);
    assert_eq!(SoundStemKind::Drums.slot_name(), SOUND_DRUMS_SLOT);
    assert_eq!(SoundStemKind::Kbd.slot_name(), SOUND_KBD_SLOT);

    let mut buf = FieldResonanceBuffer::new();
    assert!(!buf.has_musical_signal());

    // 旧スキーマ (ladyland.tracks / .energy / camera / ceiling / floor) は一切受理しない
    for legacy in ["ladyland.tracks", ENERGY_SLOT, "camera", "ceiling", "floor"] {
        assert!(
            !buf.apply_slot_update(
                legacy,
                1,
                &bytes(json!({"rms": 0.9, "peak": 1.0})),
                TimeUs(1_000)
            ),
            "legacy slot {legacy} must be ignored in SSOT direct cutover"
        );
    }
    assert!(!buf.has_musical_signal());

    // Solo Drums stem (level 0.80, peak 0.95) -> strong solo presence
    assert!(buf.apply_slot_update(
        SOUND_DRUMS_SLOT,
        1,
        &bytes(json!({
            "level": 0.80,
            "peak": 0.95,
            "muted": false,
            "voices": 3,
            "active": "909 Bunker Kit"
        })),
        TimeUs(1_000_000),
    ));
    assert!(buf.has_musical_signal());
    let drums = buf.stems().drums.as_ref().expect("drums stem present");
    assert_eq!(drums.voices, 3);
    assert_eq!(drums.active.as_deref(), Some("909 Bunker Kit"));

    let solo = buf.sample_at(TimeUs(1_000_000));
    assert!(
        (solo.energy_peak - 0.95).abs() < 1e-9,
        "peak = {}",
        solo.energy_peak
    );
    assert!(
        solo.energy_rms > 0.60,
        "solo stem RMS {} must retain strong presence",
        solo.energy_rms
    );

    // 10秒後でも強制減衰せず最新ステム値を保持する
    let held = buf.sample_at(TimeUs(11_000_000));
    assert!((held.energy_rms - solo.energy_rms).abs() < 1e-9);

    // Guitar / Bass / Kbd が加わると 4 パート合奏でさらに厚みが増す
    for (slot, active) in [
        (SOUND_GUITAR_SLOT, "Dublin"),
        (SOUND_BASS_SLOT, "Sub Monolith"),
        (SOUND_KBD_SLOT, "Glass Pad"),
    ] {
        assert!(buf.apply_slot_update(
            slot,
            1,
            &bytes(
                json!({"level": 0.80, "peak": 0.90, "muted": false, "voices": 4, "active": active})
            ),
            TimeUs(2_000_000),
        ));
    }
    let full_band = buf.sample_at(TimeUs(2_000_000));
    assert!(
        full_band.energy_rms > solo.energy_rms,
        "4-part band RMS {} must swell above solo {}",
        full_band.energy_rms,
        solo.energy_rms
    );
    assert!((full_band.energy_rms - 0.80).abs() < 1e-9);
    assert!((full_band.energy_peak - 0.95).abs() < 1e-9);

    // 古い rev は拒否
    assert!(!buf.apply_slot_update(
        SOUND_DRUMS_SLOT,
        1,
        &bytes(json!({"level": 0.0, "peak": 0.0, "muted": true})),
        TimeUs(2_100_000),
    ));

    // Drums を mute (rev=2) -> peak が 0.95 から他パートの 0.90 に下がる
    assert!(buf.apply_slot_update(
        SOUND_DRUMS_SLOT,
        2,
        &bytes(json!({"level": 0.80, "peak": 0.95, "muted": true, "voices": 3, "active": "909 Bunker Kit"})),
        TimeUs(2_200_000),
    ));
    let drums_muted = buf.sample_at(TimeUs(2_200_000));
    assert!((drums_muted.energy_peak - 0.90).abs() < 1e-9);

    // 異常値クランプ・null 安全
    assert!(buf.apply_slot_update(
        SOUND_GUITAR_SLOT,
        2,
        &bytes(json!({"level": 4.2, "peak": -1.0, "muted": false, "voices": null, "active": null})),
        TimeUs(2_300_000),
    ));
    let clamped = buf.sample_at(TimeUs(2_300_000));
    assert_eq!(clamped.energy_peak, 1.0);
    assert!(clamped.energy_rms.is_finite() && (0.0..=1.0).contains(&clamped.energy_rms));
}

#[test]
fn req_fld_002_snapshot_records_stale_cue_baseline_and_fires_ssot_cue_kinds() {
    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(
        vec![(
            CUE_SLOT.to_string(),
            4,
            bytes(json!({"seq": 9, "kind": "drop", "label": "ladyland"})),
        )],
        TimeUs(600_000_000),
    );
    assert_eq!(buf.last_cue_seq(), Some(9));
    assert_eq!(buf.sample_at(TimeUs(600_010_000)).cue_kind, None);
    assert!(!buf.has_musical_signal());

    // DarkNight 自身の echo は発火しないが seq ベースラインは更新する
    assert!(!buf.apply_slot_update(
        CUE_SLOT,
        5,
        &bytes(json!({"seq": 10, "kind": "drop", "label": "dark-night"})),
        TimeUs(600_020_000),
    ));
    assert_eq!(buf.last_cue_seq(), Some(10));
    assert_eq!(buf.sample_at(TimeUs(600_025_000)).cue_kind, None);

    // Lnx / Ladyland からの統一 4 Cue ("drop" | "build" | "break" | "pulse") が発火し空間評価に効く
    let bp = bunker();
    let surface = ControlSurfaceState::new();
    for (idx, kind) in ["drop", "build", "break", "pulse"].into_iter().enumerate() {
        let rev = 6 + idx as u64;
        let seq = 11 + idx as u64;
        let at = TimeUs(600_100_000 + (idx as i64) * 1_000_000);
        assert!(buf.apply_slot_update(
            CUE_SLOT,
            rev,
            &bytes(json!({"seq": seq, "kind": kind, "label": "lnx"})),
            at,
        ));
        let res = buf.sample_at(at);
        assert_eq!(res.cue_kind.as_deref(), Some(kind));
        assert_eq!(res.cue_at_time_us, Some(at));
        let frame = evaluate_space(&bp, &surface, &res);
        assert!(frame.entities.iter().all(|e| e.hdr_nits.is_finite()));
    }
}

#[test]
fn req_fld_002_playhead_is_local_clock_and_story_beat_phase_locks_with_jitter_tolerance() {
    let mut buf = FieldResonanceBuffer::new();
    buf.apply_snapshot_slots(Vec::new(), TimeUs(0));

    assert!(buf.apply_slot_update(
        PULSE_SLOT,
        1,
        &bytes(json!({"bpm": 120.0, "playing": true, "story_beat": 8.0})),
        TimeUs(10_000_000),
    ));
    let origin = buf.sample_at(TimeUs(10_000_000)).time_origin_us;
    assert_eq!(origin, TimeUs(6_000_000));

    let frame_us = 8_333_i64;
    for i in 0..60 {
        let now = TimeUs(10_000_000 + i * frame_us);
        let r = buf.sample_at(now);
        assert_eq!(r.playhead_time_us, now);
        assert_eq!(r.time_origin_us, origin);
        if i % 12 == 11 {
            let jitter_us = 10_000;
            let reported = (now.0 - origin.0 + jitter_us) as f64 / 500_000.0;
            buf.apply_slot_update(
                PULSE_SLOT,
                2 + i as u64,
                &bytes(json!({"bpm": 120.0, "playing": true, "story_beat": reported})),
                now,
            );
            assert_eq!(buf.sample_at(now).time_origin_us, origin);
        }
    }

    // シーク（4拍 = 2s）で再アンカー
    let t = TimeUs(12_000_000);
    let seek_beats = (t.0 - origin.0) as f64 / 500_000.0 + 4.0;
    buf.apply_slot_update(
        PULSE_SLOT,
        100,
        &bytes(json!({"bpm": 120.0, "playing": true, "story_beat": seek_beats})),
        t,
    );
    assert_eq!(
        buf.sample_at(t).time_origin_us,
        TimeUs(origin.0 - 2_000_000)
    );
}

// ───────────── REQ-FLD-003: vision.{camera,light} 双方向写像 & プランナ ─────────────

#[test]
fn req_fld_003_vision_camera_and_light_roundtrip_bidirectionally_without_echo_or_knob_crush() {
    let bp = bunker();

    // 1. 4 カメラリグの全単射 (wide / crowd / stage / orbit)
    assert_eq!(camera_index_to_vision_rig(&bp, 0), "wide");
    assert_eq!(camera_index_to_vision_rig(&bp, 1), "crowd");
    assert_eq!(camera_index_to_vision_rig(&bp, 2), "stage");
    assert_eq!(camera_index_to_vision_rig(&bp, 3), "orbit");

    assert_eq!(vision_rig_to_camera_index(&bp, "wide"), Some(0));
    assert_eq!(vision_rig_to_camera_index(&bp, "crowd"), Some(1));
    assert_eq!(vision_rig_to_camera_index(&bp, "stage"), Some(2));
    assert_eq!(vision_rig_to_camera_index(&bp, "orbit"), Some(3));
    assert_eq!(vision_rig_to_camera_index(&bp, "unknown-rig"), None);

    // 2. 初回送出: vision.camera と vision.light (released=true) のみを出力し、旧 camera/ceiling/floor は出さない
    let mut surface = ControlSurfaceState::new();
    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(5_000)); // 接続前 Cue
    let mut planner = FieldVisionPlanner::with_cue_baseline(surface.emitted_cue_count, 41);

    let init_items = planner.diff(&bp, &surface);
    assert_eq!(init_items.len(), 2, "{init_items:?}");
    assert!(init_items.iter().all(|i| i.immediate));
    assert!(
        init_items
            .iter()
            .all(|i| i.slot == VISION_CAMERA_SLOT || i.slot == VISION_LIGHT_SLOT)
    );
    assert_eq!(init_items[0].value, json!({"rig": "wide"}));
    assert_eq!(init_items[1].value["blackout"], false);
    assert_eq!(init_items[1].value["released"], true);
    assert!((init_items[1].value["ceiling"].as_f64().unwrap() - 3.625).abs() < 1e-6);
    assert!((init_items[1].value["floor"].as_f64().unwrap() - 0.35).abs() < 1e-6);

    // 無変化時は空
    assert!(planner.diff(&bp, &surface).is_empty());

    // 3. Lnx Create から vision.camera = {"rig": "stage"} が Set されたときの追従
    let cam_dir = parse_vision_directive(VISION_CAMERA_SLOT, br#"{"rig":"stage"}"#)
        .expect("parse vision.camera");
    assert_eq!(cam_dir, FieldVisionDirective::CameraRig("stage".into()));
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &cam_dir,
        TimeUs(100_000)
    ));
    assert_eq!(surface.active_camera_index, 2); // silhouette (stage)
    planner.absorb_applied_surface(&bp, &surface);
    assert!(
        planner.diff(&bp, &surface).is_empty(),
        "absorbing remote directive must prevent redundant echo Set"
    );

    // 4. Lnx Create から Blackout ON (`ceiling: 0.0, floor: 0.0, blackout: true`) が来たとき、元のノブ値を 0 に潰さない
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.80);
    surface.turn_knob(Lpd8Knob::FloorReflection, 0.60);
    let _ = planner.diff(&bp, &surface);

    let bo_on = parse_vision_directive(
        VISION_LIGHT_SLOT,
        br#"{"ceiling":0.0,"floor":0.0,"blackout":true,"released":false}"#,
    )
    .expect("parse blackout on");
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &bo_on,
        TimeUs(200_000)
    ));
    assert!(surface.blackout);
    assert!(
        (surface.effective_knob_unit(Lpd8Knob::CeilingIntensity) - 0.80).abs() < 1e-6,
        "blackout must not crush K1 knob position"
    );
    assert!(
        (surface.effective_knob_unit(Lpd8Knob::FloorReflection) - 0.60).abs() < 1e-6,
        "blackout must not crush K4 knob position"
    );
    planner.absorb_applied_surface(&bp, &surface);
    assert!(planner.diff(&bp, &surface).is_empty());

    // 5. Lnx Create から Blackout OFF + 照明値 (`ceiling: 2.2, floor: 0.5`) が来たとき正確に逆写像される
    let bo_off = parse_vision_directive(
        VISION_LIGHT_SLOT,
        br#"{"ceiling":2.2,"floor":0.5,"blackout":false,"released":false}"#,
    )
    .expect("parse blackout off");
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &bo_off,
        TimeUs(300_000)
    ));
    assert!(!surface.blackout);
    let expected_k1 = (2.2 - 0.25) / 4.5;
    assert!((surface.effective_knob_unit(Lpd8Knob::CeilingIntensity) - expected_k1).abs() < 1e-6);
    assert!((surface.effective_knob_unit(Lpd8Knob::FloorReflection) - 0.5).abs() < 1e-6);

    // 6. Lnx Create から Release (`{"released": true, "blackout": false}`) が来たとき override 解除される
    let rel = parse_vision_directive(VISION_LIGHT_SLOT, br#"{"released":true,"blackout":false}"#)
        .expect("parse release");
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &rel,
        TimeUs(400_000)
    ));
    assert!(!surface.blackout);
    assert!(!surface.knobs[Lpd8Knob::CeilingIntensity as usize].overridden);
    assert!(
        surface.knobs[Lpd8Knob::CeilingIntensity as usize]
            .released_from
            .is_some()
    );

    // 7. グローバル単調増加 Cue seq: 他メンバーが seq=50 まで進めていたら DarkNight の SendCue は 51 を採番する
    planner.observe_cue_seq(50);
    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(500_000));
    let out = planner.diff(&bp, &surface);
    let cue_item = out.iter().find(|i| i.slot == CUE_SLOT).expect(".cue");
    assert_eq!(
        cue_item.value,
        json!({"seq": 51, "kind": "drop", "label": "dark-night"})
    );
    assert!(cue_item.immediate);
}

// ───────────────────── REQ-FLD-002: 優先調停・HUD・floor-burst 互換 ─────────────────────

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
fn req_fld_002_arbitrates_floor_burst_over_field_over_demo_and_preserves_burst_tracker() {
    let burst = live(0.9, 132.0);
    let field = live(0.5, 126.0);
    let src = LiveResonanceSources {
        burst_connected: false,
        burst_disabled: false,
        burst: &burst,
        field_connected: true,
        field_disabled: false,
        field_has_signal: true,
        field: &field,
        demo_enabled: true,
    };
    assert_eq!(src.active_source(), ResonanceSource::ClubField);
    assert_eq!(
        resolve_effective_resonance_with_field(&src, TimeUs(16_000_000), 16.0, 32.0),
        field
    );

    let hq_hud = FieldHudStatus {
        canonical: "~hq",
        has_signal: true,
    };
    let snap = HudSnapshot {
        lpd8_connected: false,
        burst_connected: false,
        burst_disabled: false,
        demo_active: false,
        pattern_name: "05_ember_awakening",
        has_pattern_error: false,
        story_badge: "",
        camera_id: "wide",
        main_pct: 72,
        density_pct: 50,
        accent_pct: 38,
        floor_pct: 64,
        blackout: false,
    };
    let title = format_localized_hud_title_with_field(AppLocale::En, &snap, Some(hq_hud));
    assert!(title.contains("| Field:~hq]"), "{title}");
    assert_eq!(
        format_localized_hud_title_with_field(AppLocale::En, &snap, None),
        format_localized_hud_title(AppLocale::En, &snap)
    );

    // floor-burst (:7880) 専用 OutboundSurfaceTracker は引き続き無傷
    let bp = bunker();
    let mut surface = ControlSurfaceState::new();
    let mut burst_tracker = OutboundSurfaceTracker::new();
    let _ = burst_tracker.diff(&bp, &surface);
    surface.hit_pad(Lpd8Pad::SendCue, TimeUs(100_000));
    let items = burst_tracker.diff(&bp, &surface);
    assert!(items.iter().any(|i| i.slot == CUE_SLOT));
}

#[test]
fn req_fld_003_planner_per_slot_absorption_preserves_unabsorbed_local_override_diff() {
    let bp = bunker();
    let mut surface = ControlSurfaceState::new();
    // ローカルで照明 K1 だけ override 済み、カメラは snapshot から "stage" を引き継いだ状況を再現
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 1.0);
    let cam_dir = FieldVisionDirective::CameraRig("stage".to_string());
    assert!(apply_vision_directive(
        &mut surface,
        &bp,
        &cam_dir,
        TimeUs(0)
    ));

    let mut planner = FieldVisionPlanner::with_cue_baseline(0, 0);
    planner.absorb_applied_directive(&bp, &surface, &cam_dir);

    let items = planner.diff(&bp, &surface);
    assert_eq!(
        items.len(),
        1,
        "absorbed camera must not re-emit while local light override must emit: {items:?}"
    );
    assert_eq!(items[0].slot, VISION_LIGHT_SLOT);
    assert!((items[0].value["ceiling"].as_f64().unwrap() - 4.75).abs() < 1e-6);
}

#[test]
fn sec_f17_field_resonance_bounds_story_elapsed_time_for_120fps_f32_shader_precision() {
    use night_core::derive_bunker_uniforms;

    let bp = bunker();
    let surface = ControlSurfaceState::new();
    let mut buf = FieldResonanceBuffer::new();

    // 1. Over-cap elapsed durations (e.g. 10,000,000 beats @ 120 BPM = 5e6 s, or 10,000 beats @ 1 BPM = 6e5 s)
    // would degrade f32 shader time ULP >= 0.06s..64s and freeze 120fps animation; they must not anchor time_origin_us.
    for (rev, payload) in [
        (
            1_u64,
            br#"{"bpm":120.0,"playing":true,"story_beat":10000000.0}"#.as_slice(),
        ),
        (
            2_u64,
            br#"{"bpm":1.0,"playing":true,"story_beat":10000.0}"#.as_slice(),
        ),
    ] {
        assert!(buf.apply_slot_update(PULSE_SLOT, rev, payload, TimeUs(10_000_000)));
        let r_a = buf.sample_at(TimeUs(10_000_000));
        let r_b = buf.sample_at(TimeUs(10_008_333)); // +1 frame @ 120fps
        assert_eq!(r_a.time_origin_us, TimeUs(0));
        let u_a = derive_bunker_uniforms(&bp, &surface, &r_a, 16.0 / 9.0);
        let u_b = derive_bunker_uniforms(&bp, &surface, &r_b, 16.0 / 9.0);
        assert!(
            u_b.cam_up_time[3] > u_a.cam_up_time[3],
            "120fps shader time must advance smoothly when excessive story_beat is rejected"
        );
    }

    // 2. Exact 9-hour boundary (32,400 s: 64,800 beats @ 120 BPM and 540 beats @ 1 BPM) is accepted
    // AND maintains < 2ms f32 ULP so every 120fps frame (8.333ms) strictly advances cam_up_time[3].
    for (rev, payload) in [
        (
            3_u64,
            br#"{"bpm":120.0,"playing":true,"story_beat":64800.0}"#.as_slice(),
        ),
        (
            4_u64,
            br#"{"bpm":1.0,"playing":true,"story_beat":540.0}"#.as_slice(),
        ),
    ] {
        assert!(buf.apply_slot_update(PULSE_SLOT, rev, payload, TimeUs(10_000_000)));
        let r_a = buf.sample_at(TimeUs(10_000_000));
        let r_b = buf.sample_at(TimeUs(10_008_333));
        assert_ne!(r_a.time_origin_us, TimeUs(0));
        let u_a = derive_bunker_uniforms(&bp, &surface, &r_a, 16.0 / 9.0);
        let u_b = derive_bunker_uniforms(&bp, &surface, &r_b, 16.0 / 9.0);
        assert!(
            u_b.cam_up_time[3] > u_a.cam_up_time[3],
            "120fps shader time must strictly advance at 9-hour max story_elapsed_us boundary (t_a={}, t_b={})",
            u_a.cam_up_time[3],
            u_b.cam_up_time[3]
        );
    }
}
