// Action: mem_1Chm3m3fva3YZL2Gvz4gGF
// Spec: docs/spec/10-standalone-demo-and-i18n.md (REQ-W2F-001, REQ-W2F-002)

use night_core::{
    AppLocale, HudSnapshot, ResonanceInput, TimeUs, UserPrefs, evaluate_demo_resonance,
    format_localized_hud_title, resolve_effective_resonance,
};

#[test]
fn req_w2f_001_demo_resonance_generates_bounded_124bpm_pulse_and_yields_to_live_floor_burst() {
    let demo_mid = evaluate_demo_resonance(TimeUs(16_000_000), 16.0, 32.0);
    assert_eq!(demo_mid.pulse_bpm, Some(124.0));
    assert!(
        demo_mid.energy_rms > 0.15 && demo_mid.energy_rms <= 1.0,
        "demo rms must be active and normalized, got {}",
        demo_mid.energy_rms
    );
    assert!(
        demo_mid.energy_peak >= demo_mid.energy_rms && demo_mid.energy_peak <= 1.0,
        "demo peak must be normalized, got {}",
        demo_mid.energy_peak
    );
    assert_eq!(demo_mid.cue_kind.as_deref(), Some("drop"));
    assert!(demo_mid.cue_at_time_us.is_some());

    // Long-running 24-hour stability check (no NaN or precision collapse)
    let demo_24h = evaluate_demo_resonance(TimeUs(86_400_000_000), 18.5, 32.0);
    assert!(demo_24h.energy_rms.is_finite() && (0.0..=1.0).contains(&demo_24h.energy_rms));
    assert!(demo_24h.energy_peak.is_finite() && (0.0..=1.0).contains(&demo_24h.energy_peak));

    let live_res = ResonanceInput {
        time_origin_us: TimeUs(1_000),
        playhead_time_us: TimeUs(9_500_000),
        energy_rms: 0.81,
        energy_peak: 0.97,
        pulse_bpm: Some(132.0),
        cue_kind: Some("chorus".to_string()),
        cue_at_time_us: Some(TimeUs(9_400_000)),
    };

    // 1. Live FloorBurst connected -> live stream ALWAYS wins over demo
    let chosen_live =
        resolve_effective_resonance(true, false, true, &live_res, TimeUs(9_500_000), 9.5, 32.0);
    assert_eq!(chosen_live, live_res);

    // 2. FloorBurst disconnected + demo enabled -> standalone demo pulse drives the bunker
    let chosen_demo = resolve_effective_resonance(
        false,
        false,
        true,
        &ResonanceInput::default(),
        TimeUs(16_000_000),
        16.0,
        32.0,
    );
    assert_eq!(chosen_demo.pulse_bpm, Some(124.0));
    assert!(chosen_demo.energy_peak > 0.25);

    // 3. FloorBurst disconnected + demo disabled -> hushed zero-energy standby
    let chosen_quiet = resolve_effective_resonance(
        false,
        false,
        false,
        &ResonanceInput::default(),
        TimeUs(16_000_000),
        16.0,
        32.0,
    );
    assert_eq!(chosen_quiet.energy_rms, 0.0);
    assert_eq!(chosen_quiet.energy_peak, 0.0);
    assert_eq!(chosen_quiet.pulse_bpm, None);
    assert_eq!(chosen_quiet.playhead_time_us, TimeUs(16_000_000));
}

#[test]
fn req_w2f_002_locale_defaults_to_english_cycles_live_and_roundtrips_kdl_preferences() {
    assert_eq!(AppLocale::default(), AppLocale::En);
    assert_eq!(AppLocale::En.code(), "en");
    assert_eq!(AppLocale::En.display_name(), "English");
    assert_eq!(AppLocale::Ja.display_name(), "日本語");
    assert_eq!(AppLocale::De.display_name(), "Deutsch");

    assert_eq!(AppLocale::En.next(), AppLocale::Ja);
    assert_eq!(AppLocale::Ja.next(), AppLocale::De);
    assert_eq!(AppLocale::De.next(), AppLocale::En);

    assert_eq!(AppLocale::from_code("EN"), Some(AppLocale::En));
    assert_eq!(AppLocale::from_code("ja-JP"), Some(AppLocale::Ja));
    assert_eq!(AppLocale::from_code("de_DE"), Some(AppLocale::De));
    assert_eq!(AppLocale::from_code("fr"), None);

    // KDL roundtrip for all 3 locales
    for (locale, demo) in [
        (AppLocale::En, true),
        (AppLocale::Ja, false),
        (AppLocale::De, true),
    ] {
        let prefs = UserPrefs {
            locale,
            standalone_demo: demo,
        };
        let kdl = prefs.to_kdl();
        let parsed = UserPrefs::parse_kdl(&kdl);
        assert_eq!(parsed, prefs);
    }

    // Corrupted / empty input falls back safely to English + standalone_demo = true
    assert_eq!(
        UserPrefs::parse_kdl("not valid {{{ kdl"),
        UserPrefs {
            locale: AppLocale::En,
            standalone_demo: true,
        }
    );

    let snap = HudSnapshot {
        lpd8_connected: false,
        burst_connected: false,
        burst_disabled: false,
        demo_active: true,
        pattern_name: "05_ember_awakening",
        has_pattern_error: false,
        story_badge: " | Story:showcase_32s 4.2/32s",
        camera_id: "wide",
        main_pct: 72,
        density_pct: 50,
        accent_pct: 38,
        floor_pct: 64,
        blackout: true,
    };

    let hud_en = format_localized_hud_title(AppLocale::En, &snap);
    let hud_ja = format_localized_hud_title(AppLocale::Ja, &snap);
    let hud_de = format_localized_hud_title(AppLocale::De, &snap);

    assert!(
        hud_en.contains("EN") && hud_en.contains("Demo:124BPM") && hud_en.contains("Intensity:72%")
    );
    assert!(hud_ja.contains("JA") && hud_ja.contains("デモ:124BPM") && hud_ja.contains("輝度:72%"));
    assert!(
        hud_de.contains("DE")
            && hud_de.contains("Demo:124BPM")
            && hud_de.contains("Intensität:72%")
            && hud_de.contains("Pattern:")
            && hud_de.contains("[BLACKOUT]"),
        "German HUD must keep international stage terms while localizing labels: {hud_de}"
    );
}
