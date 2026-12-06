import Foundation

/// Three-language live localization model shared with the Chronista four-brothers suite (`en` [Default] / `ja` / `de`).
///
/// International studio & stage terms (`Scene`, `Pattern`, `Story`, `Cue`, `MIDI`, `BPM`,
/// `Blackout`, `Flash`, `FloorBurst`, `LPD8`) remain untranslated across all three languages.
enum AppLanguage: String, CaseIterable, Identifiable {
    case en
    case ja
    case de

    static let storageKey = "darknight.appLanguage"
    static let demoPulseKey = "darknight.demoPulseEnabled"

    var id: String { rawValue }

    var displayName: String {
        switch self {
        case .en: return "English"
        case .ja: return "日本語"
        case .de: return "Deutsch"
        }
    }

    var shortBadge: String {
        switch self {
        case .en: return "EN"
        case .ja: return "JA"
        case .de: return "DE"
        }
    }

    func text(_ en: String, _ ja: String, _ de: String) -> String {
        switch self {
        case .en: return en
        case .ja: return ja
        case .de: return de
        }
    }

    /// Loads persisted user selection, defaulting strictly to `.en` on first launch
    /// (never auto-switching from OS locale).
    static func loadPersisted() -> AppLanguage {
        guard let raw = UserDefaults.standard.string(forKey: storageKey),
              let parsed = AppLanguage(rawValue: raw) else {
            return .en
        }
        return parsed
    }

    func persist() {
        UserDefaults.standard.set(rawValue, forKey: Self.storageKey)
    }
}
