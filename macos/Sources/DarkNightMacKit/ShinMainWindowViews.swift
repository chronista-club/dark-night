// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-001..REQ-WIN-004)
// シン・Main Window (CUEdgeShell: upEdge グローバルバー・左5動詞 CURail + L-Peek・右インスペクタ CURail・5ステージ面)

import AppKit
import CreoUI
import SwiftUI

public struct ShinMainWindowView: View {
    @ObservedObject public var appState: DarkNightAppState
    @ObservedObject public var themeStore: DarkNightThemeStore

    @State private var leftPeekWidth: CGFloat = 240
    @State private var rightPeekWidth: CGFloat = 280
    @State private var keyMonitor: Any?

    public init(appState: DarkNightAppState, themeStore: DarkNightThemeStore) {
        self.appState = appState
        self.themeStore = themeStore
    }

    public var body: some View {
        ThemedContainer(themeStore: themeStore, language: appState.language) {
            InnerShellView(
                appState: appState,
                themeStore: themeStore,
                leftPeekWidth: $leftPeekWidth,
                rightPeekWidth: $rightPeekWidth
            )
        }
        .frame(minWidth: 1080, minHeight: 680)
        .onAppear {
            appState.start()
            installKeyboardMonitor()
        }
        .onDisappear {
            if let monitor = keyMonitor {
                NSEvent.removeMonitor(monitor)
                keyMonitor = nil
            }
        }
    }

    private func installKeyboardMonitor() {
        guard keyMonitor == nil else { return }
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            // TextField 編集中 (Play 以外) はキーを奪わない
            if !appState.shell.isPerformanceLocked,
               let responder = NSApp.keyWindow?.firstResponder,
               responder is NSTextView
            {
                return event
            }
            if event.modifierFlags.intersection([.command, .control, .option]).isEmpty {
                switch event.charactersIgnoringModifiers?.lowercased() {
                case "1":
                    appState.selectCameraIndex(0)
                    return nil
                case "2":
                    appState.selectCameraIndex(1)
                    return nil
                case "3":
                    appState.selectCameraIndex(2)
                    return nil
                case "4":
                    appState.selectCameraIndex(3)
                    return nil
                case "b":
                    appState.toggleBlackout()
                    return nil
                case " ", "f":
                    appState.triggerFlash()
                    return nil
                case "c":
                    appState.sendCue("drop")
                    return nil
                case "r":
                    appState.releaseOverrides()
                    return nil
                case "0":
                    appState.selectPattern(nil)
                    return nil
                default:
                    if event.keyCode == 48 { // Tab
                        appState.stepPattern(delta: event.modifierFlags.contains(.shift) ? -1 : 1)
                        return nil
                    }
                }
            }
            return event
        }
    }
}

private struct ThemedContainer<Content: View>: View {
    @ObservedObject var themeStore: DarkNightThemeStore
    let language: AppLanguage
    let content: Content

    init(themeStore: DarkNightThemeStore, language: AppLanguage, @ViewBuilder content: () -> Content) {
        self.themeStore = themeStore
        self.language = language
        self.content = content()
    }

    var body: some View {
        content
            .creoTheme(themeStore.resolvedTheme)
            .preferredColorScheme(themeStore.preferredColorScheme)
            .environment(\.appLanguage, language)
    }
}

private struct InnerShellView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var themeStore: DarkNightThemeStore
    @Binding var leftPeekWidth: CGFloat
    @Binding var rightPeekWidth: CGFloat

    var body: some View {
        CUEdgeShell(upEdgeSpan: .full, downEdgeSpan: .center) {
            centerStageContent
        } upEdge: {
            GlobalStageBarView(
                appState: appState,
                fieldLink: appState.fieldLink,
                lnxLink: appState.lnxLink,
                themeStore: themeStore
            )
        } leftEdge: {
            CURail(
                registry: leftRailRegistry,
                pathname: appState.shell.leftPathname,
                onNavigate: { route in appState.shell.navigateLeftRail(route: route) },
                region: .leftEdge,
                peekWidth: leftPeekWidth,
                peekOpen: appState.shell.currentPosture.leftPeekOpen
            )
        } rightEdge: {
            CURail(
                registry: rightRailRegistry,
                pathname: appState.shell.rightPathname,
                onNavigate: { route in appState.shell.navigateRightRail(route: route) },
                region: .rightEdge,
                peekWidth: rightPeekWidth,
                peekOpen: appState.shell.currentPosture.rightPeekOpen
            )
        } downEdge: {
            MiniLabStageDockView(appState: appState, lnxLink: appState.lnxLink)
        }
        .background(theme.surfaceBgBase)
    }

    private var leftRailRegistry: [CURailDef] {
        WorkspaceStage.allCases.enumerated().map { idx, stage in
            CURailDef(
                id: stage.rawValue,
                icon: { AnyView(CreoIcon(stage.creoIcon, size: CreoUITokens.typographyIconXs)) },
                labelKey: stage.localizedTitle(in: language),
                route: stage.route,
                order: idx,
                anchor: .top,
                peek: {
                    AnyView(LeftStagePeekView(
                        stage: stage,
                        appState: appState,
                        fieldLink: appState.fieldLink,
                        onCollapse: {
                            var p = appState.shell.currentPosture
                            p.leftPeekOpen = false
                            appState.shell.currentPosture = p
                        }
                    ))
                }
            )
        }
    }

    private var rightRailRegistry: [CURailDef] {
        RightInspectorTab.allCases.enumerated().map { idx, tab in
            CURailDef(
                id: tab.rawValue,
                icon: { AnyView(CreoIcon(tab.creoIcon, size: CreoUITokens.typographyIconXs)) },
                labelKey: tab.localizedTitle(in: language),
                route: tab.route,
                order: idx,
                anchor: tab.anchor,
                badge: tab == .log && !appState.logs.isEmpty ? "\(appState.logs.count)" : nil,
                peek: {
                    AnyView(RightInspectorPeekView(tab: tab, appState: appState, fieldLink: appState.fieldLink))
                }
            )
        }
    }

    @ViewBuilder
    private var centerStageContent: some View {
        switch appState.shell.workspaceStage {
        case .compose:
            VStack(spacing: 0) {
                ComposeSpatialOverviewBar(appState: appState, fieldLink: appState.fieldLink)
                ComposeNodeFlowView(appState: appState, fieldLink: appState.fieldLink)
            }
        case .play:
            PlayStageView(appState: appState, fieldLink: appState.fieldLink)
        case .mix:
            MixStageView(appState: appState, fieldLink: appState.fieldLink)
        case .edit:
            EditStageView(appState: appState, fieldLink: appState.fieldLink)
        case .produce:
            ProduceStageView(appState: appState, fieldLink: appState.fieldLink)
        }
    }
}

// MARK: - upEdge: GlobalStageBarView

private struct GlobalStageBarView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var fieldLink: DarkNightFieldLink
    @ObservedObject var lnxLink: DarkNightLnxLink
    @ObservedObject var themeStore: DarkNightThemeStore

    var body: some View {
        let stage = appState.shell.workspaceStage
        let stagePeekOpen = appState.shell.currentPosture.leftPeekOpen
        let ssot = fieldLink.ssot

        HStack(spacing: CreoUITokens.spacingS) {
            // Stage Name Pill (Ladyland と共通: クリックで現ステージ L-Peek を開閉)
            Button {
                appState.shell.navigateLeftRail(route: stage.route)
            } label: {
                HStack(spacing: 5) {
                    CreoIcon(stage.creoIcon, size: 12)
                        .foregroundStyle(stagePeekOpen ? theme.brandPrimary : theme.textPrimary)
                    Text(stage.localizedTitle(in: language))
                        .font(DarkNightFont.caption.bold())
                }
                .foregroundColor(stagePeekOpen ? theme.brandPrimary : theme.textPrimary)
                .padding(.horizontal, 9)
                .padding(.vertical, 4)
                .background(Capsule().fill(stagePeekOpen ? theme.brandPrimarySubtle : theme.surfaceBgSubtle))
                .overlay(Capsule().strokeBorder(stagePeekOpen ? theme.brandPrimary : theme.surfaceBorder, lineWidth: 1))
            }
            .buttonStyle(.plain)
            .help(stage.localizedTooltip(in: language))

            if stage.isPerformanceLocked {
                HStack(spacing: 4) {
                    CreoIcon(.pushPinFill, size: 11)
                    Text(language.text("Locked", "ロック中", "Gesperrt"))
                }
                .font(DarkNightFont.caption.bold())
                .foregroundColor(theme.semanticSuccessText)
                .padding(.horizontal, 7)
                .padding(.vertical, 3)
                .background(Capsule().fill(theme.semanticSuccessSubtle))
            }

            Divider().frame(height: 18)

            // Principal club-field Status & BPM Pill
            HStack(spacing: 6) {
                Circle()
                    .fill(fieldLink.connected ? theme.semanticSuccessText : theme.textTertiary.opacity(0.45))
                    .frame(width: 7, height: 7)
                CreoIcon(.plugsConnected, size: 12)
                    .foregroundStyle(fieldLink.connected ? theme.brandPrimary : theme.textTertiary)
                Text(fieldLink.config.target.canonical)
                    .font(DarkNightFont.caption.bold())
                    .foregroundColor(theme.textPrimary)
                if let bpm = ssot.pulse?.bpm {
                    Text(String(format: "%.1f BPM", bpm))
                        .font(DarkNightFont.captionNumber)
                        .foregroundColor(theme.brandPrimary)
                }
                if ssot.pulse?.playing == true {
                    CreoIcon(.play, size: 10)
                        .foregroundStyle(theme.semanticSuccessText)
                }
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 4)
            .background(Capsule().fill(theme.surfaceBgSubtle))

            // Camera & Quick Performance Actions
            HStack(spacing: 4) {
                HStack(spacing: 4) {
                    CreoIcon(.eye, size: 12)
                        .foregroundStyle(theme.brandSecondary)
                    Text(appState.activeCameraRig)
                        .font(DarkNightFont.captionNumber)
                        .foregroundColor(theme.brandSecondary)
                }
                .padding(.horizontal, 7)
                .padding(.vertical, 3)
                .background(Capsule().fill(theme.surfaceBgSubtle))

                Button {
                    appState.toggleBlackout()
                } label: {
                    Text("Blackout")
                        .font(DarkNightFont.caption.bold())
                        .foregroundColor(appState.isBlackout ? theme.semanticWarningText : theme.textSecondary)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(appState.isBlackout ? theme.semanticWarningSubtle : theme.surfaceBgSubtle))
                }
                .buttonStyle(.plain)

                Button {
                    appState.triggerFlash()
                } label: {
                    Text("Flash")
                        .font(DarkNightFont.caption.bold())
                        .foregroundColor(theme.textSecondary)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(theme.surfaceBgSubtle))
                }
                .buttonStyle(.plain)

                if appState.hasLightingOverride {
                    Button {
                        appState.releaseOverrides()
                    } label: {
                        Text(language.text("Release", "解放", "Freigeben"))
                            .font(DarkNightFont.caption.bold())
                            .foregroundColor(theme.brandPrimary)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 3)
                            .background(Capsule().fill(theme.brandPrimarySubtle))
                    }
                    .buttonStyle(.plain)
                }
            }

            Spacer(minLength: 8)

            // MIDI Gear Pill (lnx: Arturia MiniLab mkII / AKAI LPD8 mk2)
            HStack(spacing: 4) {
                Circle()
                    .fill(lnxLink.anyGearLeased ? theme.semanticSuccessText : theme.textTertiary.opacity(0.45))
                    .frame(width: 6, height: 6)
                Text(lnxLink.activeGearBadgeTitle)
                    .font(DarkNightFont.captionNumber)
                    .foregroundColor(lnxLink.anyGearLeased ? theme.textPrimary : theme.textTertiary)
            }
            .padding(.horizontal, 7)
            .padding(.vertical, 3)
            .background(Capsule().fill(theme.surfaceBgSubtle))

            // Theme Menu (12 CreoThemes = 6 Families × Dark/Light) & Language Menu (EN / JA / DE)
            Menu {
                Section(language.text("Theme Family", "テーマ系統", "Themenfamilie")) {
                    ForEach(CreoThemeFamily.orderedForMenu, id: \.self) { fam in
                        Button {
                            themeStore.family = fam
                        } label: {
                            if themeStore.family == fam {
                                Label(fam.displayTitle, systemImage: "checkmark")
                            } else {
                                Text(fam.displayTitle)
                            }
                        }
                    }
                }
                Divider()
                Section(language.text("Appearance", "外観", "Erscheinungsbild")) {
                    ForEach(ThemeAppearance.allCases) { app in
                        Button {
                            themeStore.appearance = app
                        } label: {
                            if themeStore.appearance == app {
                                Label(app.localizedLabel(in: language), systemImage: "checkmark")
                            } else {
                                Text(app.localizedLabel(in: language))
                            }
                        }
                    }
                }
            } label: {
                CreoIcon(.palette, size: 14)
                    .foregroundStyle(theme.textSecondary)
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
            .accessibilityLabel(language.text("Theme & Appearance", "テーマと外観", "Thema & Darstellung"))

            Menu {
                ForEach(AppLanguage.allCases) { option in
                    Button {
                        appState.language = option
                    } label: {
                        if option == appState.language {
                            Label(option.displayName, systemImage: "checkmark")
                        } else {
                            Text(option.displayName)
                        }
                    }
                }
            } label: {
                Text(appState.language.rawValue.uppercased())
                    .font(DarkNightFont.captionNumber.bold())
                    .foregroundColor(theme.textSecondary)
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
        }
        .padding(.horizontal, CreoUITokens.spacingM)
        .padding(.vertical, 6)
        .frame(minHeight: 40)
        .background(theme.surfaceSurface)
        .overlay(alignment: .bottom) {
            Rectangle().fill(theme.surfaceBorder).frame(height: 1)
        }
    }
}

// MARK: - leftEdge L-Peek: 5動詞ステージ専用の目次ナビ

private struct LeftStagePeekView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    let stage: WorkspaceStage
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var fieldLink: DarkNightFieldLink
    let onCollapse: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    CreoIcon(stage.creoIcon, size: 13)
                        .foregroundStyle(theme.brandPrimary)
                    Text(stage.localizedTitle(in: language))
                        .font(DarkNightFont.deskHeading)
                        .foregroundColor(theme.textPrimary)
                    Spacer()
                    Button(action: onCollapse) {
                        CreoIcon(.sidebarLeft, size: 12)
                            .foregroundStyle(theme.textSecondary)
                            .frame(width: 22, height: 22)
                            .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgSubtle))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(language.text("Collapse Stage Panel", "ステージパネルを折りたたむ", "Bühnenleiste einklappen"))
                }
                Text(stage.localizedTooltip(in: language))
                    .font(DarkNightFont.deskCaption)
                    .foregroundColor(theme.textTertiary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(CreoUITokens.spacingM)

            Rectangle().fill(theme.surfaceBorder).frame(height: 1)

            ScrollView {
                VStack(alignment: .leading, spacing: CreoUITokens.spacingS) {
                    switch stage {
                    case .compose:
                        composeOutline
                    case .play:
                        playSetlist
                    case .mix:
                        mixGroups
                    case .edit:
                        editPatternsList
                    case .produce:
                        produceHealth
                    }
                }
                .padding(CreoUITokens.spacingM)
            }
        }
        .background(theme.surfaceSurface)
    }

    private var composeOutline: some View {
        let nodes: [(ComposeNodeID, String)] = [
            (.ceilingGrid, "Ceiling Grid (112 HDR)"),
            (.floorAndFog, "Floor & Fog"),
            (.pattern, "Pattern (\(appState.activePatternTitle))"),
            (.cameraRig, "Camera (\(appState.activeCameraRig))"),
            (.visionLight, "vision.light"),
            (.visionCamera, "vision.camera"),
            (.fieldSSOT, "FIELD \(fieldLink.config.target.canonical)"),
        ]
        return VStack(alignment: .leading, spacing: 5) {
            Text(language.text("SPACE & FIELD NODES", "空間・FIELD ノード目次", "RAUM- & FIELD-KNOTEN"))
                .font(DarkNightFont.chipHeading)
                .foregroundColor(theme.textTertiary)
            ForEach(nodes, id: \.0) { id, label in
                let selected = appState.selectedComposeNode == id
                Button {
                    appState.selectedComposeNode = id
                    appState.shell.openInspector()
                } label: {
                    HStack(spacing: 6) {
                        CreoIcon(id.creoIcon, size: 12)
                            .foregroundStyle(selected ? theme.brandPrimary : theme.textSecondary)
                        Text(label)
                            .font(DarkNightFont.deskBody)
                            .foregroundColor(selected ? theme.brandPrimary : theme.textPrimary)
                            .lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 5)
                    .background(
                        RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
                            .fill(selected ? theme.brandPrimarySubtle : theme.surfaceBgSubtle)
                    )
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var playSetlist: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(language.text("LIVE CAMERA CUTS", "ライブカメラ切替", "LIVE-KAMERAS"))
                .font(DarkNightFont.chipHeading)
                .foregroundColor(theme.textTertiary)
            ForEach(Array(NightEngineBridge.cameraRigs.enumerated()), id: \.offset) { idx, rig in
                let active = appState.activeCameraIndex == idx
                Button {
                    appState.selectCameraIndex(idx)
                } label: {
                    HStack {
                        Text("[\(idx + 1)] \(rig)")
                            .font(DarkNightFont.deskBody.weight(.semibold))
                        Spacer()
                    }
                    .foregroundColor(active ? theme.brandSecondary : theme.textPrimary)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 5)
                    .background(
                        RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
                            .fill(active ? theme.brandSecondarySubtle : theme.surfaceBgSubtle)
                    )
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var mixGroups: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(language.text("LIGHTING PRESETS", "調光リセット", "LICHT-PRESETS"))
                .font(DarkNightFont.chipHeading)
                .foregroundColor(theme.textTertiary)
            Button {
                appState.releaseOverrides()
            } label: {
                Label(
                    language.text("Release All Overrides", "全オーバーライド解放", "Alle Overrides freigeben"),
                    systemImage: "arrow.counterclockwise"
                )
                .font(DarkNightFont.deskBody)
                .foregroundColor(theme.brandPrimary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(8)
                .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusS).fill(theme.brandPrimarySubtle))
            }
            .buttonStyle(.plain)
        }
    }

    private var editPatternsList: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(language.text("BUNDLED LUAU PATTERNS", "同梱 LUAU パターン", "LUAU-MUSTER"))
                .font(DarkNightFont.chipHeading)
                .foregroundColor(theme.textTertiary)
            Button {
                appState.selectPattern(nil)
            } label: {
                Text("0 · Origin Bypass (Static Grid)")
                    .font(DarkNightFont.deskCaption)
                    .foregroundColor(appState.activePatternIndex < 0 ? theme.brandPrimary : theme.textSecondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(6)
                    .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgSubtle))
            }
            .buttonStyle(.plain)

            ForEach(Array(NightEngineBridge.bundledPatterns.enumerated()), id: \.offset) { idx, pat in
                Button {
                    appState.selectPattern(idx)
                } label: {
                    Text("\(idx + 1) · \(pat)")
                        .font(DarkNightFont.deskCaption)
                        .foregroundColor(appState.activePatternIndex == idx ? theme.brandPrimary : theme.textPrimary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(6)
                        .background(
                            RoundedRectangle(cornerRadius: CreoUITokens.radiusXs)
                                .fill(appState.activePatternIndex == idx ? theme.brandPrimarySubtle : theme.surfaceBgSubtle)
                        )
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var produceHealth: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(language.text("OUTPUT HEALTH", "出力健全性", "AUSGANGSSTATUS"))
                .font(DarkNightFont.chipHeading)
                .foregroundColor(theme.textTertiary)
            Text(String(format: "EDR Headroom: %.2fx", appState.edrMaxHeadroom))
                .font(DarkNightFont.deskNumber)
                .foregroundColor(theme.textPrimary)
            Text("Field: \(appState.fieldLink.connected ? "Connected" : "Standby")")
                .font(DarkNightFont.deskCaption)
                .foregroundColor(appState.fieldLink.connected ? theme.semanticSuccessText : theme.textTertiary)
        }
    }
}

// MARK: - rightEdge R-Peek: Inspector / LPD8 / Log

private struct RightInspectorPeekView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    let tab: RightInspectorTab
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var fieldLink: DarkNightFieldLink
    @State private var targetDraft: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                CreoIcon(tab.creoIcon, size: 13)
                    .foregroundStyle(theme.brandPrimary)
                Text(tab.localizedTitle(in: language))
                    .font(DarkNightFont.deskHeading)
                    .foregroundColor(theme.textPrimary)
                Spacer()
            }
            .padding(CreoUITokens.spacingM)

            Rectangle().fill(theme.surfaceBorder).frame(height: 1)

            ScrollView {
                VStack(alignment: .leading, spacing: CreoUITokens.spacingM) {
                    switch tab {
                    case .inspector:
                        selectedNodeInspector
                    case .lpd8:
                        lpd8SurfaceInspector
                    case .log:
                        logInspector
                    }
                }
                .padding(CreoUITokens.spacingM)
            }
        }
        .background(theme.surfaceSurface)
    }

    @ViewBuilder
    private var selectedNodeInspector: some View {
        switch appState.selectedComposeNode {
        case .ceilingGrid, .visionLight:
            Text(language.text("Ceiling & Lighting Rig", "天井グリッド・照明調整", "Decken- & Licht-Rig"))
                .font(DarkNightFont.deskHeading)
                .foregroundColor(theme.textPrimary)
            knobSliderRow(1)
            knobSliderRow(2)
            knobSliderRow(3)
            knobSliderRow(5)
        case .floorAndFog:
            Text(language.text("Floor Reflection & Master", "床面反射・ディマー", "Bodenreflexion & Master"))
                .font(DarkNightFont.deskHeading)
                .foregroundColor(theme.textPrimary)
            knobSliderRow(4)
            knobSliderRow(7)
            knobSliderRow(8)
        case .pattern:
            Text(language.text("Luau Pattern Module", "Luau パターン選択", "Luau-Mustermodul"))
                .font(DarkNightFont.deskHeading)
                .foregroundColor(theme.textPrimary)
            knobSliderRow(7)
            ForEach(Array(NightEngineBridge.bundledPatterns.enumerated()), id: \.offset) { idx, pat in
                Button {
                    appState.selectPattern(idx)
                } label: {
                    HStack {
                        Text(pat).font(DarkNightFont.deskCaption)
                        Spacer()
                        if appState.activePatternIndex == idx {
                            CreoIcon(.check, size: 12)
                        }
                    }
                    .foregroundColor(appState.activePatternIndex == idx ? theme.brandPrimary : theme.textPrimary)
                    .padding(6)
                    .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgSubtle))
                }
                .buttonStyle(.plain)
            }
        case .cameraRig, .visionCamera:
            Text(language.text("Camera Rig Selection", "カメラカット & 周回", "Kamera-Rig-Auswahl"))
                .font(DarkNightFont.deskHeading)
                .foregroundColor(theme.textPrimary)
            ForEach(NightEngineBridge.cameraRigs, id: \.self) { rig in
                Button {
                    appState.selectCameraRig(rig)
                } label: {
                    HStack(spacing: 6) {
                        CreoIcon(.eye, size: 12)
                            .foregroundStyle(appState.activeCameraRig == rig ? theme.brandSecondary : theme.textSecondary)
                        Text(rig).font(DarkNightFont.deskBody)
                        Spacer()
                        if appState.activeCameraRig == rig {
                            CreoIcon(.check, size: 12)
                                .foregroundStyle(theme.brandSecondary)
                        }
                    }
                    .foregroundColor(theme.textPrimary)
                    .padding(7)
                    .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusS).fill(theme.surfaceBgSubtle))
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(appState.activeCameraRig == rig ? .isSelected : [])
            }
            knobSliderRow(6)
        case .soundStem(let part):
            let stem = fieldLink.ssot.stems[part]
            HStack(spacing: 6) {
                CreoIcon(part.creoIcon, size: 13)
                    .foregroundStyle(part.accentColor)
                Text("\(part.displayTitle) (\(part.slotName))")
                    .font(DarkNightFont.deskHeading)
                    .foregroundColor(theme.textPrimary)
            }
            Text("Active: \(stem?.active ?? "–")")
                .font(DarkNightFont.deskBody)
                .foregroundColor(theme.textSecondary)
            Text("Voices: \(stem?.voices ?? 0) · Muted: \(stem?.muted == true ? "Yes" : "No")")
                .font(DarkNightFont.deskCaption)
                .foregroundColor(theme.textTertiary)
            Text(String(format: "Level: %.0f%% · Peak: %.0f%%", (stem?.level ?? 0) * 100, (stem?.peak ?? 0) * 100))
                .font(DarkNightFont.deskNumber)
                .foregroundColor(part.accentColor)
        case .fieldSSOT:
            HStack(spacing: 6) {
                CreoIcon(.plugsConnected, size: 13)
                    .foregroundStyle(theme.brandPrimary)
                Text("FIELD (\(fieldLink.config.target.canonical))")
                    .font(DarkNightFont.deskHeading)
                    .foregroundColor(theme.textPrimary)
            }
            Text("Endpoint: \(fieldLink.config.address.canonical)")
                .font(DarkNightFont.deskCaption)
                .foregroundColor(theme.textSecondary)
            Text("Scope: \(fieldLink.config.target.scope.badgeTitle(in: language))\(fieldLink.config.isAutoDiscover ? " · Auto" : "")")
                .font(DarkNightFont.deskCaption)
                .foregroundColor(theme.textSecondary)
            if !appState.shell.isPerformanceLocked {
                HStack(spacing: 4) {
                    TextField("~hq / @owner~name", text: $targetDraft)
                        .textFieldStyle(.roundedBorder)
                        .font(DarkNightFont.deskCaption)
                    Button(language.text("Join", "切替", "Beitreten")) {
                        switch ClubFieldTarget.parse(targetDraft.trimmingCharacters(in: .whitespacesAndNewlines)) {
                        case .success(let parsed):
                            fieldLink.switchTarget(parsed)
                            targetDraft = ""
                        case .failure(let err):
                            fieldLink.onLog?("field: \(err.localizedGuidance(in: language))")
                        }
                    }
                    .font(DarkNightFont.deskCaption)
                    if !fieldLink.config.isAutoDiscover {
                        Button(language.text("Auto", "自動", "Auto")) {
                            fieldLink.switchToAutoDiscover()
                            targetDraft = ""
                        }
                        .font(DarkNightFont.deskCaption)
                    }
                }
            }
            Divider()
            Text(language.text("Raw SSOT Slots (\(fieldLink.remoteSlots.count))", "同期中 SSOT スロット (\(fieldLink.remoteSlots.count))", "SSOT-Slots (\(fieldLink.remoteSlots.count))"))
                .font(DarkNightFont.chipHeading)
                .foregroundColor(theme.textTertiary)
            ForEach(fieldLink.remoteSlots.keys.sorted(), id: \.self) { key in
                if let state = fieldLink.remoteSlots[key] {
                    HStack {
                        Text(key).font(DarkNightFont.deskCaption.bold()).foregroundColor(theme.textPrimary)
                        Spacer()
                        Text("rev \(state.rev)").font(DarkNightFont.chip).foregroundColor(theme.textTertiary)
                    }
                }
            }
        }
    }

    private func knobSliderRow(_ index1Based: Int) -> some View {
        let desc = SpatialKnobDescriptor.all[index1Based - 1]
        let val = appState.knobValues[index1Based - 1]
        let overridden = appState.knobOverridden[index1Based - 1]

        return VStack(alignment: .leading, spacing: 3) {
            HStack {
                Text("K\(index1Based)")
                    .font(DarkNightFont.chipBold)
                    .foregroundColor(overridden ? theme.brandPrimary : theme.textTertiary)
                    .padding(.horizontal, 4)
                    .padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgBase))
                Text(desc.localizedTitle(in: language))
                    .font(DarkNightFont.deskCaption)
                    .foregroundColor(theme.textPrimary)
                Spacer()
                Text("\(Int((val * 100).rounded()))%")
                    .font(DarkNightFont.deskNumber)
                    .foregroundColor(theme.textSecondary)
            }
            Slider(
                value: Binding(
                    get: { appState.knobValues[index1Based - 1] },
                    set: { appState.setKnob(index1Based, value: $0) }
                ),
                in: 0.0...1.0
            )
            .tint(theme.brandPrimary)
        }
    }

    private var lpd8SurfaceInspector: some View {
        let padLabels = ["Cam 1", "Cam 2", "Cam 3", "Cam 4", "Blackout", "Flash", "Cue", "Release"]
        let gearTitle = appState.lnxLink.minilabLeased
            ? "Arturia MiniLab mkII (16 Encoders · 2×8 Pads)"
            : "AKAI LPD8 mk2 (8 Pads × 8 Knobs)"
        return VStack(alignment: .leading, spacing: CreoUITokens.spacingM) {
            Text(gearTitle)
                .font(DarkNightFont.deskHeading)
                .foregroundColor(theme.textPrimary)

            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 6), count: 4), spacing: 6) {
                ForEach(0..<8, id: \.self) { pad in
                    Button {
                        triggerVirtualPad(pad)
                    } label: {
                        VStack(spacing: 3) {
                            Text("P\(pad + 1)")
                                .font(DarkNightFont.chipBold)
                            Text(padLabels[pad])
                                .font(DarkNightFont.chip)
                                .lineLimit(1)
                        }
                        .foregroundColor(theme.textPrimary)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 8)
                        .background(
                            RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
                                .fill(appState.padLEDColors[pad].opacity(0.28))
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
                                .strokeBorder(appState.padLEDColors[pad], lineWidth: 1.5)
                        )
                    }
                    .buttonStyle(.plain)
                }
            }

            Divider()

            ForEach(1...8, id: \.self) { k in
                knobSliderRow(k)
            }
        }
    }

    private func triggerVirtualPad(_ index0: Int) {
        switch index0 {
        case 0...3: appState.selectCameraIndex(index0)
        case 4: appState.toggleBlackout()
        case 5: appState.triggerFlash()
        case 6: appState.sendCue("drop")
        case 7: appState.releaseOverrides()
        default: break
        }
    }

    private var logInspector: some View {
        VStack(alignment: .leading, spacing: 4) {
            if appState.logs.isEmpty {
                Text(language.text("No events yet.", "ログはまだありません", "Noch keine Einträge."))
                    .font(DarkNightFont.deskCaption)
                    .foregroundColor(theme.textTertiary)
            } else {
                ForEach(Array(appState.logs.enumerated().reversed()), id: \.offset) { _, line in
                    Text(line)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundColor(theme.textSecondary)
                        .textSelection(.enabled)
                }
            }
        }
    }
}

// MARK: - Stage 2: Play (生 Metal EDR フルステージ演奏面・編集ロック ON)

private struct PlayStageView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var fieldLink: DarkNightFieldLink

    var body: some View {
        ZStack(alignment: .topLeading) {
            BunkerMetalView(appState: appState, interactiveSculpt: true)
                .frame(maxWidth: .infinity, maxHeight: .infinity)

            // 上縁の控えめなライブ共鳴ストリップ
            HStack(spacing: 10) {
                ForEach(BandPart.allCases) { part in
                    let lv = fieldLink.ssot.stems[part]?.level ?? 0
                    HStack(spacing: 4) {
                        Text(part.shortTitle)
                            .font(DarkNightFont.chipBold)
                            .foregroundColor(part.accentColor)
                        RoundedRectangle(cornerRadius: 2)
                            .fill(part.accentColor.opacity(0.85))
                            .frame(width: max(4, CGFloat(lv) * 44), height: 5)
                    }
                }
                Spacer()
                Text("Pattern: \(appState.activePatternTitle) · [Drag] Sculpt · [RightClick/1-4] Camera · [Space] Flash · [B] Blackout")
                    .font(DarkNightFont.chip)
                    .foregroundColor(.white.opacity(0.75))
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Color.black.opacity(0.38))
        }
        .background(Color.black)
    }
}

// MARK: - Stage 3: Mix (8ch 調光フェーダー卓 & 4 ステム感度モニタ)

private struct MixStageView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var fieldLink: DarkNightFieldLink

    var body: some View {
        VStack(alignment: .leading, spacing: CreoUITokens.spacingL) {
            HStack {
                Text(language.text("8-Channel Spatial Lighting Console", "8ch 空間調光フェーダー卓", "8-Kanal-Raumlichtpult"))
                    .font(DarkNightFont.bodyBold)
                    .foregroundColor(theme.textPrimary)
                Spacer()
                Button {
                    appState.releaseOverrides()
                } label: {
                    Label(language.text("Release All Overrides", "全オーバーライド解放", "Overrides freigeben"), systemImage: "arrow.counterclockwise")
                        .font(DarkNightFont.caption.bold())
                        .foregroundColor(theme.brandPrimary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusS).fill(theme.brandPrimarySubtle))
                }
                .buttonStyle(.plain)
            }

            HStack(alignment: .bottom, spacing: CreoUITokens.spacingM) {
                ForEach(SpatialKnobDescriptor.all) { desc in
                    let val = appState.knobValues[desc.index1Based - 1]
                    let over = appState.knobOverridden[desc.index1Based - 1]
                    VStack(spacing: 8) {
                        Text("\(Int((val * 100).rounded()))%")
                            .font(DarkNightFont.deskNumber)
                            .foregroundColor(over ? theme.brandPrimary : theme.textSecondary)

                        GeometryReader { geo in
                            ZStack(alignment: .bottom) {
                                RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
                                    .fill(theme.surfaceBgSubtle)
                                RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
                                    .fill(over ? theme.brandPrimary : theme.brandSecondary.opacity(0.65))
                                    .frame(height: geo.size.height * CGFloat(val))
                            }
                            .contentShape(Rectangle())
                            .gesture(
                                DragGesture(minimumDistance: 0)
                                    .onChanged { g in
                                        let ratio = 1.0 - Double(g.location.y / max(geo.size.height, 1))
                                        appState.setKnob(desc.index1Based, value: ratio)
                                    }
                            )
                        }
                        .frame(height: 220)

                        Text("K\(desc.index1Based)")
                            .font(DarkNightFont.chipBold)
                            .foregroundColor(over ? theme.brandPrimary : theme.textTertiary)
                        Text(desc.localizedTitle(in: language))
                            .font(DarkNightFont.chip)
                            .foregroundColor(theme.textSecondary)
                            .multilineTextAlignment(.center)
                            .lineLimit(2)
                            .frame(height: 26)
                    }
                    .padding(10)
                    .frame(maxWidth: .infinity)
                    .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).fill(theme.surfaceSurface))
                    .overlay(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).strokeBorder(theme.surfaceBorder, lineWidth: 1))
                }
            }
            Spacer(minLength: 0)
        }
        .padding(CreoUITokens.spacingL)
        .background(theme.surfaceBgBase)
    }
}

// MARK: - Stage 4: Edit (Luau Pattern & Story 試運転 + Demo:124BPM テスト信号ジェネレータ)

private struct EditStageView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var fieldLink: DarkNightFieldLink

    var body: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: CreoUITokens.spacingM) {
                Text(language.text("Pattern & Story Audition", "パターン & Story 試運転", "Muster- & Story-Test"))
                    .font(DarkNightFont.bodyBold)
                    .foregroundColor(theme.textPrimary)

                // Demo:124BPM テスト信号スイッチ (起動時は OFF、試運転したい時だけここで明示 ON!)
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(language.text("Test Pulse Generator (Demo 124 BPM)", "テスト共鳴ジェネレータ (124 BPM)", "Testpuls-Generator (124 BPM)"))
                            .font(DarkNightFont.deskHeading)
                            .foregroundColor(theme.textPrimary)
                        Text(language.text(
                            "Audition shader patterns when Ladyland is silent.",
                            "Ladyland 無音時にパターンの動きを確認するためのテスト信号（起動既定 OFF）",
                            "Testsignal für Muster ohne Ladyland-Audio (Standard: AUS)."
                        ))
                        .font(DarkNightFont.deskCaption)
                        .foregroundColor(theme.textTertiary)
                    }
                    Spacer()
                    Toggle("", isOn: Binding(
                        get: { appState.isDemoEnabled },
                        set: { _ in appState.toggleDemo() }
                    ))
                    .labelsHidden()
                }
                .padding(12)
                .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).fill(theme.surfaceSurface))
                .overlay(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).strokeBorder(theme.surfaceBorder, lineWidth: 1))

                // Showcase Story 再生・巻戻し
                HStack(spacing: 8) {
                    Text("Story: showcase_32s.kdl")
                        .font(DarkNightFont.deskHeading)
                        .foregroundColor(theme.textPrimary)
                    Spacer()
                    Button {
                        appState.rewindStory()
                    } label: {
                        Image(systemName: "backward.end.fill")
                    }
                    .buttonStyle(.bordered)
                    Button {
                        appState.toggleStory()
                    } label: {
                        Label(
                            appState.isStoryPlaying
                                ? language.text("Pause", "一時停止", "Pause")
                                : language.text("Play Story", "Story 再生", "Story starten"),
                            systemImage: appState.isStoryPlaying ? "pause.fill" : "play.fill"
                        )
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding(12)
                .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).fill(theme.surfaceSurface))
                .overlay(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).strokeBorder(theme.surfaceBorder, lineWidth: 1))

                Spacer()
            }
            .padding(CreoUITokens.spacingL)
            .frame(width: 420)

            Rectangle().fill(theme.surfaceBorder).frame(width: 1)

            BunkerMetalView(appState: appState, interactiveSculpt: true)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(theme.surfaceBgBase)
    }
}

// MARK: - Stage 5: Produce (PNG スチル書き出し・EDR 健全性監査・Apple Vision Pro DNVP 配信)

private struct ProduceStageView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject var appState: DarkNightAppState
    @ObservedObject var fieldLink: DarkNightFieldLink

    var body: some View {
        VStack(alignment: .leading, spacing: CreoUITokens.spacingL) {
            Text(language.text("Produce & Spatial Delivery", "収録・スナップショット・Vision Pro 送出", "Produktion & Vision-Pro-Ausgabe"))
                .font(DarkNightFont.bodyBold)
                .foregroundColor(theme.textPrimary)

            HStack(alignment: .top, spacing: CreoUITokens.spacingL) {
                // 1. スチル書き出しカード
                VStack(alignment: .leading, spacing: 10) {
                    Text(language.text("1080p Metal Still Capture", "1080p Metal スチル撮影", "1080p-Metal-Standbild"))
                        .font(DarkNightFont.deskHeading)
                        .foregroundColor(theme.textPrimary)
                    Button {
                        appState.captureStillPNG()
                    } label: {
                        Label(language.text("Capture PNG Frame", "現在の空間を PNG 保存", "PNG-Frame speichern"), systemImage: "camera.aperture")
                            .font(DarkNightFont.deskBody.weight(.semibold))
                            .foregroundColor(theme.brandPrimary)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusS).fill(theme.brandPrimarySubtle))
                    }
                    .buttonStyle(.plain)

                    if let saved = appState.lastCapturedStillURL {
                        Text(saved.lastPathComponent)
                            .font(DarkNightFont.deskCaption)
                            .foregroundColor(theme.semanticSuccessText)
                        Button(language.text("Reveal in Finder", "Finder で表示", "Im Finder zeigen")) {
                            NSWorkspace.shared.activateFileViewerSelecting([saved])
                        }
                        .font(DarkNightFont.deskCaption)
                    }
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .topLeading)
                .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).fill(theme.surfaceSurface))
                .overlay(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).strokeBorder(theme.surfaceBorder, lineWidth: 1))

                // 2. Apple Vision Pro DNVP ストリーム & EDR 健全性
                VStack(alignment: .leading, spacing: 10) {
                    Text("Apple Vision Pro (DNVP UDP Sync)")
                        .font(DarkNightFont.deskHeading)
                        .foregroundColor(theme.textPrimary)
                    Toggle(
                        language.text("Stream Live State to Vision Pro", "Vision Pro へ空間状態をライブ送出", "Live-Status an Vision Pro senden"),
                        isOn: $appState.visionProStreamingEnabled
                    )
                    .font(DarkNightFont.deskBody)

                    HStack(spacing: 4) {
                        TextField("Vision Pro IP", text: $appState.visionProTargetHost)
                            .textFieldStyle(.roundedBorder)
                            .font(DarkNightFont.deskCaption)
                        Text(":")
                            .font(DarkNightFont.deskNumber)
                            .foregroundColor(theme.textSecondary)
                        TextField(
                            "7889",
                            text: Binding(
                                get: { String(appState.visionProTargetPort) },
                                set: { raw in
                                    if let p = UInt16(raw), p > 0 {
                                        appState.visionProTargetPort = p
                                    }
                                }
                            )
                        )
                        .textFieldStyle(.roundedBorder)
                        .font(DarkNightFont.deskNumber)
                        .frame(width: 64)
                    }

                    TextField(
                        language.text(
                            "Vision Pro Pairing Token (DNVP v2 HMAC)",
                            "Vision Pro ペアリング鍵 (DNVP v2 HMAC)",
                            "Vision Pro Kopplungsschlüssel (DNVP v2 HMAC)"
                        ),
                        text: $appState.visionProSyncToken
                    )
                    .textFieldStyle(.roundedBorder)
                    .font(DarkNightFont.deskNumber)

                    Divider()
                    Text(String(format: "Display EDR Potential Headroom: %.2fx", appState.edrMaxHeadroom))
                        .font(DarkNightFont.deskNumber)
                        .foregroundColor(theme.textSecondary)
                    Text("Principal Field (\(fieldLink.config.target.canonical)): \(fieldLink.connected ? "Connected" : "Standby")")
                        .font(DarkNightFont.deskCaption)
                        .foregroundColor(fieldLink.connected ? theme.semanticSuccessText : theme.textTertiary)
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .topLeading)
                .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).fill(theme.surfaceSurface))
                .overlay(RoundedRectangle(cornerRadius: CreoUITokens.radiusM).strokeBorder(theme.surfaceBorder, lineWidth: 1))
            }

            Spacer()
        }
        .padding(CreoUITokens.spacingL)
        .background(theme.surfaceBgBase)
    }
}
