//! 3言語ライブ切り替え基盤（`English` [Default: `en`] / `日本語` [`ja`] / `Deutsch` [`de`]）＆ KDL 設定表現。
//! Action: `mem_1Chm3m3fva3YZL2Gvz4gGF`

use club_kdl::Document;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppLocale {
    #[default]
    En,
    Ja,
    De,
}

impl AppLocale {
    pub const ALL: [AppLocale; 3] = [AppLocale::En, AppLocale::Ja, AppLocale::De];

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ja => "ja",
            Self::De => "de",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Ja => "JA",
            Self::De => "DE",
        }
    }

    pub fn display_name(self) -> &'static str {
        self.text("English", "日本語", "Deutsch")
    }

    pub fn next(self) -> Self {
        match self {
            Self::En => Self::Ja,
            Self::Ja => Self::De,
            Self::De => Self::En,
        }
    }

    pub fn from_code(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().to_ascii_lowercase();
        let prefix = trimmed.split(['-', '_']).next().unwrap_or("");
        match prefix {
            "en" => Some(Self::En),
            "ja" => Some(Self::Ja),
            "de" => Some(Self::De),
            _ => None,
        }
    }

    /// Resolves English / Japanese / German copy in the exact `(en, ja, de)` order used by `Ladyland`.
    pub fn text<'a>(self, en: &'a str, ja: &'a str, de: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Ja => ja,
            Self::De => de,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPrefs {
    pub locale: AppLocale,
    pub standalone_demo: bool,
}

impl Default for UserPrefs {
    fn default() -> Self {
        Self {
            locale: AppLocale::En,
            standalone_demo: true,
        }
    }
}

impl UserPrefs {
    pub fn to_kdl(self) -> String {
        let demo_lit = if self.standalone_demo {
            "#true"
        } else {
            "#false"
        };
        format!(
            "preferences {{\n    language \"{}\"\n    standalone-demo {}\n}}\n",
            self.locale.code(),
            demo_lit
        )
    }

    pub fn parse_kdl(src: &str) -> Self {
        let defaults = Self::default();
        let Ok(doc) = Document::parse(src) else {
            return defaults;
        };
        let Some(root) = doc.as_node().child("preferences") else {
            return defaults;
        };
        let locale = root
            .child("language")
            .and_then(|n| n.arg(0))
            .and_then(|v| v.as_string())
            .and_then(AppLocale::from_code)
            .unwrap_or(defaults.locale);
        let standalone_demo = root
            .child("standalone-demo")
            .and_then(|n| n.arg(0))
            .and_then(|v| v.as_bool())
            .unwrap_or(defaults.standalone_demo);

        Self {
            locale,
            standalone_demo,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HudSnapshot<'a> {
    pub lpd8_connected: bool,
    pub burst_connected: bool,
    pub burst_disabled: bool,
    pub demo_active: bool,
    pub pattern_name: &'a str,
    pub has_pattern_error: bool,
    pub story_badge: &'a str,
    pub camera_id: &'a str,
    pub main_pct: i32,
    pub density_pct: i32,
    pub accent_pct: i32,
    pub floor_pct: i32,
    pub blackout: bool,
}

/// Formats the live window HUD title in `en` / `ja` / `de`, keeping international
/// music/stage vocabulary (`Pattern`, `Story`, `Cue`, `MIDI`, `BPM`, `FloorBurst`, `LPD8`, `BLACKOUT`).
pub fn format_localized_hud_title(locale: AppLocale, s: &HudSnapshot<'_>) -> String {
    format_localized_hud_title_with_field(locale, s, None)
}

/// `club-field` の接続状態（HUD 表示用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldHudStatus<'a> {
    /// 正規アドレス（`#studio` / `@anycreative#hq`）
    pub canonical: &'a str,
    /// Field 上に音楽信号（`sound.{guitar,bass,drums,kbd}` / `.pulse` / ライブ `.cue`）がある
    pub has_signal: bool,
}

/// [`format_localized_hud_title`] に `club-field` バッジを加えた版。`field` は接続中のときだけ `Some`。
/// `FloorBurst:LIVE` が最優先。次に `Field:#studio`、空 Field で Demo 動作中は `Field:#studio+Demo:124BPM`。
pub fn format_localized_hud_title_with_field(
    locale: AppLocale,
    s: &HudSnapshot<'_>,
    field: Option<FieldHudStatus<'_>>,
) -> String {
    let lpd_badge = if s.lpd8_connected {
        "LPD8:MIDI"
    } else {
        locale.text("LPD8:Standby", "LPD8:待機", "LPD8:Bereit")
    };

    let demo_badge = locale.text("Demo:124BPM", "デモ:124BPM", "Demo:124BPM");
    let burst_live = s.burst_connected && !s.burst_disabled;
    let burst_badge: std::borrow::Cow<'_, str> = match field {
        Some(f) if !burst_live && (f.has_signal || !s.demo_active) => {
            format!("Field:{}", f.canonical).into()
        }
        Some(f) if !burst_live => format!("Field:{}+{}", f.canonical, demo_badge).into(),
        _ if burst_live => "FloorBurst:LIVE".into(),
        _ if s.demo_active => demo_badge.into(),
        _ if s.burst_disabled => locale
            .text("FloorBurst:OFF", "FloorBurst:OFF", "FloorBurst:AUS")
            .into(),
        _ => locale
            .text("FloorBurst:Standby", "FloorBurst:待機", "FloorBurst:Bereit")
            .into(),
    };

    let err_badge = if s.has_pattern_error { "!ERR" } else { "" };
    let cam_label = locale.text("Cam", "カメラ", "Kamera");
    let main_label = locale.text("Intensity", "輝度", "Intensität");
    let dens_label = locale.text("Density", "密度", "Dichte");
    let acc_label = locale.text("Accent", "アクセント", "Akzent");
    let floor_label = locale.text("Floor", "床反射", "Boden");
    let blackout_badge = if s.blackout { " [BLACKOUT]" } else { "" };

    format!(
        "DarkNight [{} | {} | {}] — Pattern:{}{}{} | {}:{} | {}:{}% | {}:{}% | {}:{}% | {}:{}%{}",
        locale.short_badge(),
        lpd_badge,
        burst_badge,
        s.pattern_name,
        err_badge,
        s.story_badge,
        cam_label,
        s.camera_id,
        main_label,
        s.main_pct,
        dens_label,
        s.density_pct,
        acc_label,
        s.accent_pct,
        floor_label,
        s.floor_pct,
        blackout_badge,
    )
}
