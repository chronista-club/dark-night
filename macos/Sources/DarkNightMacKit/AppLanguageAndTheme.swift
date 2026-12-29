// Action: mem_1CiDbnCiW33pxJQW5eHnut, mem_1CiUUHMrLzdykKhENDyDdy
// 3言語基盤 (en [Default] / ja / de)・視距離ベースフォント・CreoUI v0.40 12テーマ (6ファミリー) 注入

import CreoUI
import SwiftUI

public enum AppLanguage: String, CaseIterable, Codable, Identifiable, Sendable {
    case en
    case ja
    case de

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .en: return "English"
        case .ja: return "日本語"
        case .de: return "Deutsch"
        }
    }

    public func text(_ en: String, _ ja: String, _ de: String) -> String {
        switch self {
        case .en: return en
        case .ja: return ja
        case .de: return de
        }
    }

    public func next() -> AppLanguage {
        switch self {
        case .en: return .ja
        case .ja: return .de
        case .de: return .en
        }
    }
}

private struct AppLanguageKey: EnvironmentKey {
    static let defaultValue: AppLanguage = .en
}

public extension EnvironmentValues {
    var appLanguage: AppLanguage {
        get { self[AppLanguageKey.self] }
        set { self[AppLanguageKey.self] = newValue }
    }
}

/// LadylandFont と共通の「視距離（stage 15pt / desk 13pt / chip 9pt）」フォント体系
public enum DarkNightFont {
    public static let stageBase: CGFloat = 15
    public static let stageSmall: CGFloat = 13
    public static let chipSize: CGFloat = 9
    public static let deskBase: CGFloat = 13
    public static let deskSmall: CGFloat = 12

    public static let body = Font.system(size: stageBase)
    public static let bodyBold = Font.system(size: stageBase, weight: .semibold)
    public static let number = Font.system(size: stageBase).monospacedDigit()
    public static let caption = Font.system(size: stageSmall)
    public static let captionNumber = Font.system(size: stageSmall).monospacedDigit()

    public static let chip = Font.system(size: chipSize)
    public static let chipBold = Font.system(size: chipSize, weight: .bold)
    public static let chipHeading = Font.system(size: chipSize, weight: .semibold)

    public static let deskBody = Font.system(size: deskBase)
    public static let deskHeading = Font.system(size: deskBase, weight: .semibold)
    public static let deskNumber = Font.system(size: deskBase).monospacedDigit()
    public static let deskCaption = Font.system(size: deskSmall)
}

public enum ThemeAppearance: String, CaseIterable, Codable, Identifiable, Sendable {
    case dark
    case light

    public var id: String { rawValue }

    public func localizedLabel(in language: AppLanguage) -> String {
        switch self {
        case .dark: return language.text("Dark", "ダーク", "Dunkel")
        case .light: return language.text("Light", "ライト", "Hell")
        }
    }
}

@MainActor
public final class DarkNightThemeStore: ObservableObject {
    @Published public var family: CreoThemeFamily = .mint {
        didSet { persist() }
    }
    @Published public var appearance: ThemeAppearance = .dark {
        didSet { persist() }
    }

    private let defaultsKey = "darknight.theme"

    public init() {
        if let raw = UserDefaults.standard.string(forKey: defaultsKey) {
            let parts = raw.split(separator: "/")
            if parts.count == 2,
               let f = CreoThemeFamily(rawValue: String(parts[0])),
               let a = ThemeAppearance(rawValue: String(parts[1]))
            {
                self.family = f
                self.appearance = a
            }
        }
    }

    public var resolvedTheme: CreoTheme {
        appearance == .dark ? family.dark : family.light
    }

    public var preferredColorScheme: ColorScheme {
        appearance == .dark ? .dark : .light
    }

    private func persist() {
        UserDefaults.standard.set("\(family.rawValue)/\(appearance.rawValue)", forKey: defaultsKey)
    }
}

public extension CreoThemeFamily {
    /// CreoUI v0.40 全 6 ファミリー（12 テーマ）のメニュー表示順
    static let orderedForMenu: [CreoThemeFamily] = [
        .mint,
        .sora,
        .tale,
        .ichimi,
        .oldschool,
        .contrast,
    ]

    /// CreoUI Design System 公式の Title Case 表示名（#278 Ichimi Bass 含む）
    var displayTitle: String {
        switch self {
        case .mint: return "Mint"
        case .sora: return "Sora"
        case .tale: return "Tale"
        case .ichimi: return "Ichimi Bass"
        case .oldschool: return "Old School"
        case .contrast: return "Contrast"
        }
    }
}
