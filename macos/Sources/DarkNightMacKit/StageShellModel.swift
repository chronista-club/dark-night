// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-001)
// 左 CURail 5 動詞ステージ (Compose / Play / Mix / Edit / Produce) と右 CURail インスペクタの純粋状態機械

import CreoUI
import Foundation

public enum WorkspaceStage: String, CaseIterable, Codable, Identifiable, Sendable {
    case compose
    case play
    case mix
    case edit
    case produce

    public var id: String { rawValue }
    public var route: String { "/\(rawValue)" }

    public var icon: String {
        switch self {
        case .compose: return "point.3.connected.trianglepath.dotted"
        case .play: return "sparkles.tv"
        case .mix: return "slider.vertical.3"
        case .edit: return "timeline.selection"
        case .produce: return "film.stack"
        }
    }

    public var isPerformanceLocked: Bool {
        self == .play
    }

    public var isProduceStage: Bool {
        self == .produce
    }

    public func localizedTitle(in language: AppLanguage) -> String {
        switch self {
        case .compose: return language.text("Compose", "Compose", "Compose")
        case .play: return language.text("Play", "Play", "Play")
        case .mix: return language.text("Mix", "Mix", "Mix")
        case .edit: return language.text("Edit", "Edit", "Edit")
        case .produce: return language.text("Produce", "Produce", "Produce")
        }
    }

    public func localizedTooltip(in language: AppLanguage) -> String {
        switch self {
        case .compose:
            return language.text(
                "Wire spatial rigs and monitor Field SSOT in static standby",
                "静止待機で空間リグと Field SSOT の結線を仕込む",
                "Raum-Rigs und Field-SSOT im Ruhezustand einrichten"
            )
        case .play:
            return language.text(
                "Perform live HDR bunker lighting & cameras (edits locked)",
                "本番 HDR バンカー空間を即興演奏（破壊的編集ロック）",
                "HDR-Bunker live spielen (Bearbeitung gesperrt)"
            )
        case .mix:
            return language.text(
                "Balance 8-channel lighting faders and resonance sensitivity",
                "8ch 調光フェーダーと共鳴感度のバランスを整える",
                "8-Kanal-Lichtfader und Resonanzempfindlichkeit abstimmen"
            )
        case .edit:
            return language.text(
                "Audition Luau patterns and Story sequences with test pulse",
                "Luau パターンと Story シーケンスを試運転・編集",
                "Luau-Muster und Story-Sequenzen testen"
            )
        case .produce:
            return language.text(
                "Capture stills, check EDR headroom, and stream to Vision Pro",
                "スチル撮影・EDR ヘッドルーム健全性・Vision Pro 送出",
                "Standbilder, EDR-Headroom und Vision-Pro-Streaming"
            )
        }
    }
}

public enum RightInspectorTab: String, CaseIterable, Codable, Identifiable, Sendable {
    case inspector
    case lpd8
    case log

    public var id: String { rawValue }
    public var route: String { "/\(rawValue)" }

    public var anchor: CURailAnchor {
        self == .log ? .bottom : .top
    }

    public var icon: String {
        switch self {
        case .inspector: return "slider.horizontal.3"
        case .lpd8: return "square.grid.4x3.fill"
        case .log: return "text.alignleft"
        }
    }

    public func localizedTitle(in language: AppLanguage) -> String {
        switch self {
        case .inspector: return language.text("Inspector", "インスペクタ", "Inspektor")
        case .lpd8: return "LPD8"
        case .log: return language.text("Log", "ログ", "Protokoll")
        }
    }
}

public struct StagePosture: Codable, Equatable, Sendable {
    public var leftPeekOpen: Bool
    public var rightPeekOpen: Bool
    public var rightTab: RightInspectorTab

    public init(
        leftPeekOpen: Bool,
        rightPeekOpen: Bool,
        rightTab: RightInspectorTab = .inspector
    ) {
        self.leftPeekOpen = leftPeekOpen
        self.rightPeekOpen = rightPeekOpen
        self.rightTab = rightTab
    }

    public static func defaultPosture(for stage: WorkspaceStage) -> StagePosture {
        switch stage {
        case .compose:
            return StagePosture(leftPeekOpen: false, rightPeekOpen: true, rightTab: .inspector)
        case .play:
            return StagePosture(leftPeekOpen: false, rightPeekOpen: false, rightTab: .inspector)
        case .mix, .edit:
            return StagePosture(leftPeekOpen: false, rightPeekOpen: false, rightTab: .inspector)
        case .produce:
            return StagePosture(leftPeekOpen: false, rightPeekOpen: true, rightTab: .inspector)
        }
    }
}

public struct StageShellState: Codable, Equatable, Sendable {
    public var workspaceStage: WorkspaceStage
    public var postures: [String: StagePosture]

    public init(
        workspaceStage: WorkspaceStage = .compose,
        postures: [String: StagePosture] = [:]
    ) {
        self.workspaceStage = workspaceStage
        var normalized = postures
        if normalized[workspaceStage.rawValue] == nil {
            normalized[workspaceStage.rawValue] = StagePosture.defaultPosture(for: workspaceStage)
        }
        self.postures = normalized
    }

    public var currentPosture: StagePosture {
        get {
            postures[workspaceStage.rawValue] ?? StagePosture.defaultPosture(for: workspaceStage)
        }
        set {
            postures[workspaceStage.rawValue] = newValue
        }
    }

    public var isPerformanceLocked: Bool {
        workspaceStage.isPerformanceLocked
    }

    public var leftPathname: String {
        workspaceStage.route
    }

    public var rightPathname: String {
        let posture = currentPosture
        return posture.rightPeekOpen ? posture.rightTab.route : ""
    }

    public mutating func selectStage(_ next: WorkspaceStage, openLeftPeek: Bool = false) {
        postures[workspaceStage.rawValue] = currentPosture
        workspaceStage = next
        if postures[next.rawValue] == nil {
            postures[next.rawValue] = StagePosture.defaultPosture(for: next)
        }
        if openLeftPeek {
            var p = currentPosture
            p.leftPeekOpen = true
            currentPosture = p
        }
    }

    /// VP 方式: 別ステージ押下時はステージを切り替えて L-Peek を開く。現ステージ再押下時は L-Peek を開閉トグルする。
    public mutating func navigateLeftRail(route: String) {
        let trimmed = route.hasPrefix("/") ? String(route.dropFirst()) : route
        guard let stage = WorkspaceStage(rawValue: trimmed) else { return }
        if stage != workspaceStage {
            selectStage(stage, openLeftPeek: true)
        } else {
            var p = currentPosture
            p.leftPeekOpen.toggle()
            currentPosture = p
        }
    }

    public mutating func navigateRightRail(route: String) {
        let trimmed = route.hasPrefix("/") ? String(route.dropFirst()) : route
        guard let tab = RightInspectorTab(rawValue: trimmed) else { return }
        var p = currentPosture
        if p.rightPeekOpen && p.rightTab == tab {
            p.rightPeekOpen = false
        } else {
            p.rightTab = tab
            p.rightPeekOpen = true
        }
        currentPosture = p
    }

    public mutating func openInspector() {
        var p = currentPosture
        p.rightTab = .inspector
        p.rightPeekOpen = true
        currentPosture = p
    }
}
