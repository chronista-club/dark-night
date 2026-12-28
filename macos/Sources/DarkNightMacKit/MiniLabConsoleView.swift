// Action: mem_1CiTW5x8kkWUp2iakRwvLG
// Spec: docs/spec/13-minilab-gear-vm.md (REQ-MLAB-004), docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-005)
// 案β: Compose 上部 112 灯空間俯瞰ストリップ + CUEdgeShell.downEdge Arturia MiniLab mkII (Black Edition) コンソール

import CreoUI
import SwiftUI

// MARK: - Compose 上部 112 灯 (14 × 8) 天井リグ空間俯瞰ストリップ

public struct ComposeSpatialOverviewBar: View {
    private static let overviewTickTimer = Timer.publish(every: 0.05, on: .main, in: .common).autoconnect()

    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject public var appState: DarkNightAppState
    @ObservedObject public var fieldLink: DarkNightFieldLink

    public init(appState: DarkNightAppState, fieldLink: DarkNightFieldLink) {
        self.appState = appState
        self.fieldLink = fieldLink
    }

    public var body: some View {
        let previewOpen = appState.miniLabConsole.fieldPreviewExpanded

        HStack(spacing: CreoUITokens.spacingM) {
            // 配置A 左: 16:9 生 Metal EDR 3D Field ライブ投影ペイン (オンデマンド + 動作中 30fps)
            if previewOpen {
                composeFieldPreviewMonitor
            }

            // 配置A 中: 14 × 8 = 112 Ceiling Rig Matrix (clickable -> selects Ceiling Grid node)
            Button {
                appState.selectedComposeNode = .ceilingGrid
                appState.shell.openInspector()
            } label: {
                HStack(spacing: 10) {
                    ceilingMatrixCanvas
                        .frame(width: previewOpen ? 204 : 196, height: previewOpen ? 92 : 62)
                        .background(
                            RoundedRectangle(cornerRadius: 6)
                                .fill(Color(red: 0.03, green: 0.04, blue: 0.06))
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 6)
                                .strokeBorder(theme.surfaceBorder, lineWidth: 1)
                        )

                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 5) {
                            CreoIcon(.faders, size: 12)
                                .foregroundStyle(theme.brandPrimary)
                            Text(language.text("Spatial Rig Overview", "空間リグ俯瞰 (112 HDR)", "Raum-Rig-Übersicht"))
                                .font(DarkNightFont.caption.bold())
                                .foregroundColor(theme.textPrimary)
                        }
                        Text(overviewTelemetryText)
                            .font(DarkNightFont.captionNumber)
                            .foregroundColor(appState.isBlackout ? theme.semanticWarningText : theme.textSecondary)
                        HStack(spacing: 6) {
                            Text("14×8 Panels")
                                .font(DarkNightFont.chip)
                                .foregroundColor(theme.textTertiary)
                            if fieldLink.connected {
                                Text("· \(fieldLink.config.target.canonical)")
                                    .font(DarkNightFont.chipBold)
                                    .foregroundColor(theme.brandPrimary)
                            }
                        }
                    }
                }
            }
            .buttonStyle(.plain)
            .accessibilityLabel(language.text("112-panel spatial ceiling overview", "112灯天井リグ空間俯瞰", "112-Panel-Deckenübersicht"))

            Spacer(minLength: 8)

            // 配置A 右: パターン切替 + カメラ 4 カット + 3D Field 投影ペイン開閉トグル
            VStack(alignment: .trailing, spacing: previewOpen ? 7 : 0) {
                HStack(spacing: 6) {
                    // Active Luau Pattern Switcher
                    HStack(spacing: 5) {
                        Button {
                            appState.stepPattern(delta: -1)
                        } label: {
                            CreoIcon(.chevronLeft, size: 11)
                                .foregroundStyle(theme.textSecondary)
                                .padding(4)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(language.text("Previous pattern", "前のパターン", "Vorheriges Muster"))

                        Button {
                            appState.selectedComposeNode = .pattern
                            appState.shell.openInspector()
                        } label: {
                            HStack(spacing: 5) {
                                CreoIcon(.sparkles, size: 11)
                                    .foregroundStyle(theme.brandPrimary)
                                Text(appState.activePatternTitle)
                                    .font(DarkNightFont.captionNumber)
                                    .foregroundColor(theme.textPrimary)
                                    .lineLimit(1)
                            }
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(Capsule().fill(theme.surfaceBgSubtle))
                            .overlay(Capsule().strokeBorder(theme.surfaceBorder, lineWidth: 1))
                        }
                        .buttonStyle(.plain)

                        Button {
                            appState.stepPattern(delta: 1)
                        } label: {
                            CreoIcon(.chevronRight, size: 11)
                                .foregroundStyle(theme.textSecondary)
                                .padding(4)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(language.text("Next pattern", "次のパターン", "Nächstes Muster"))
                    }

                    if !previewOpen {
                        cameraRigPillsRow
                    }

                    // 3D Field 投影ペイン開閉トグル
                    Button {
                        appState.miniLabConsole.toggleFieldPreview()
                    } label: {
                        HStack(spacing: 4) {
                            CreoIcon(.eye, size: 11)
                                .foregroundStyle(previewOpen ? theme.brandPrimary : theme.textSecondary)
                            Text(language.text("3D Field", "3D 投影", "3D-Feld"))
                                .font(DarkNightFont.chipBold)
                                .foregroundColor(previewOpen ? theme.brandPrimary : theme.textSecondary)
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(
                            Capsule().fill(previewOpen ? theme.brandPrimarySubtle : theme.surfaceBgSubtle)
                        )
                        .overlay(
                            Capsule().strokeBorder(
                                previewOpen ? theme.brandPrimary : theme.surfaceBorder,
                                lineWidth: 1
                            )
                        )
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(language.text("Toggle 3D Field preview pane", "3D Field投影ペイン表示切替", "3D-Feld-Vorschau umschalten"))
                    .accessibilityAddTraits(previewOpen ? .isSelected : [])
                }

                if previewOpen {
                    cameraRigPillsRow
                }
            }
        }
        .padding(.horizontal, CreoUITokens.spacingM)
        .padding(.vertical, 8)
        .background(theme.surfaceSurface)
        .overlay(alignment: .bottom) {
            Rectangle().fill(theme.surfaceBorder).frame(height: 1)
        }
        .onAppear {
            appState.tickComposeOverview()
        }
        .onReceive(Self.overviewTickTimer) { _ in
            if appState.shell.workspaceStage == .compose {
                appState.tickComposeOverviewIfActive()
            }
        }
    }

    private var composeFieldPreviewMonitor: some View {
        ZStack(alignment: .topLeading) {
            BunkerMetalView(
                appState: appState,
                interactiveSculpt: false,
                preferredFPS: 30.0,
                demandDriven: true
            )
            .frame(width: 208, height: 117)
            .clipShape(RoundedRectangle(cornerRadius: 7))

            HStack(spacing: 4) {
                HStack(spacing: 4) {
                    CreoIcon(.eye, size: 10)
                        .foregroundStyle(Color(red: 0.30, green: 0.84, blue: 1.0))
                    Text("FIELD 3D · \(appState.activeCameraRig)")
                        .font(.system(size: 9, weight: .bold, design: .monospaced))
                        .foregroundColor(.white.opacity(0.92))
                }
                .padding(.horizontal, 6)
                .padding(.vertical, 2.5)
                .background(Capsule().fill(Color.black.opacity(0.58)))

                Spacer(minLength: 4)

                Button {
                    appState.shell.selectStage(.play, openLeftPeek: false)
                } label: {
                    HStack(spacing: 3) {
                        CreoIcon(.play, size: 8)
                            .foregroundStyle(Color.white.opacity(0.88))
                        Text("Play")
                            .font(.system(size: 8.5, weight: .bold))
                            .foregroundColor(.white.opacity(0.88))
                    }
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2.5)
                    .background(Capsule().fill(Color.black.opacity(0.58)))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(language.text("Open full Play stage", "Playフルステージを開く", "Vollbild-Play-Bühne öffnen"))
            }
            .padding(5)
            .frame(width: 208)
        }
        .frame(width: 208, height: 117)
        .overlay(
            RoundedRectangle(cornerRadius: 7)
                .strokeBorder(theme.surfaceBorder, lineWidth: 1)
        )
    }

    private var cameraRigPillsRow: some View {
        HStack(spacing: 4) {
            ForEach(Array(NightEngineBridge.cameraRigs.enumerated()), id: \.offset) { idx, rig in
                let active = appState.activeCameraIndex == idx
                Button {
                    appState.selectCameraIndex(idx)
                } label: {
                    Text(rig)
                        .font(DarkNightFont.chipBold)
                        .foregroundColor(active ? theme.brandSecondary : theme.textSecondary)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(
                            Capsule().fill(active ? theme.brandPrimarySubtle : theme.surfaceBgSubtle)
                        )
                        .overlay(
                            Capsule().strokeBorder(
                                active ? theme.brandSecondary : theme.surfaceBorder,
                                lineWidth: 1
                            )
                        )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Camera \(rig)")
                .accessibilityAddTraits(active ? .isSelected : [])
            }
        }
    }

    private var overviewTelemetryText: String {
        if appState.isBlackout {
            return "BLACKOUT · 0.00 HDR"
        }
        let ceil = Int((appState.knobValues[0] * 100.0).rounded())
        let dens = Int((appState.knobValues[1] * 100.0).rounded())
        let floor = Int((appState.knobValues[3] * 100.0).rounded())
        let dim = Int((appState.knobValues[7] * 100.0).rounded())
        let pb = appState.miniLabConsole.pitchBendBipolar
        if abs(pb) > 0.02 {
            let mult = MiniLabConsoleState.pitchTensionScale(pb)
            return String(format: "Ceil %d%% · Floor %d%% · Tension ×%.2f", ceil, floor, mult)
        }
        return "Ceil \(ceil)% · Dens \(dens)% · Floor \(floor)% · Dim \(dim)%"
    }

    private var ceilingMatrixCanvas: some View {
        let bytes = appState.ceilingOverviewRGB
        return Canvas { context, size in
            let cols = 14
            let rows = 8
            let pad: CGFloat = 5
            let gap: CGFloat = 2
            let cellW = max((size.width - pad * 2 - CGFloat(cols - 1) * gap) / CGFloat(cols), 2)
            let cellH = max((size.height - pad * 2 - CGFloat(rows - 1) * gap) / CGFloat(rows), 2)

            for tunnelRow in 0..<cols {
                for widthCol in 0..<rows {
                    let cellIdx = tunnelRow * rows + widthCol
                    let base = cellIdx * 3
                    let r = base + 2 < bytes.count ? Double(bytes[base]) / 255.0 : 0.0
                    let g = base + 2 < bytes.count ? Double(bytes[base + 1]) / 255.0 : 0.0
                    let b = base + 2 < bytes.count ? Double(bytes[base + 2]) / 255.0 : 0.0
                    let peak = max(r, max(g, b))

                    let rect = CGRect(
                        x: pad + CGFloat(tunnelRow) * (cellW + gap),
                        y: pad + CGFloat(widthCol) * (cellH + gap),
                        width: cellW,
                        height: cellH
                    )
                    let cellPath = Path(roundedRect: rect, cornerRadius: 1.6)
                    if peak < 0.02 {
                        context.fill(cellPath, with: .color(Color(red: 0.08, green: 0.10, blue: 0.14)))
                    } else {
                        let col = Color(red: r, green: g, blue: b)
                        if peak > 0.45 {
                            let haloRect = rect.insetBy(dx: -1.2, dy: -1.2)
                            context.fill(
                                Path(roundedRect: haloRect, cornerRadius: 2.4),
                                with: .color(col.opacity(0.26))
                            )
                        }
                        context.fill(cellPath, with: .color(col))
                    }
                }
            }
        }
    }
}

// MARK: - downEdge: Arturia MiniLab mkII (Black Edition) ステージドック

public struct MiniLabStageDockView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject public var appState: DarkNightAppState
    @ObservedObject public var lnxLink: DarkNightLnxLink
    @State private var virtualPitchOwned = false

    private static let topEncoderTitles: [String] = [
        "1 Ceiling*", "2 Density", "3 Accent", "4 Floor",
        "5 Kelvin", "6 Orbit", "7 Reso", "8 Dimmer",
    ]
    private static let bottomEncoderTitles: [String] = [
        "9 FineCeil*", "10 FineDens", "11 FineAcc", "12 FineFlr",
        "13 FineKlv", "14 FineOrb", "15 FineRes", "16 FineDim",
    ]
    private static let bank1PadSubtitles: [String] = [
        "Wide", "Crowd", "Stage", "Orbit",
        "Blackout", "Flash", "Cue", "Release",
    ]
    private static let bank2PadSubtitles: [String] = [
        "01 Breathe", "02 Chase", "03 Ripple", "04 Matrix",
        "05 Ember", "06 Scan", "07 Rain", "08 Cathed",
    ]

    public init(appState: DarkNightAppState, lnxLink: DarkNightLnxLink) {
        self.appState = appState
        self.lnxLink = lnxLink
    }

    public var body: some View {
        let console = appState.miniLabConsole

        VStack(spacing: 0) {
            dockHeaderBar(console: console)

            if console.dockExpanded {
                VStack(spacing: 7) {
                    upperControlDeck(console: console)
                    if console.keybedExpanded {
                        MiniLab25KeybedView(
                            console: console,
                            onNoteDown: { note in appState.pressVirtualMiniLabKey(note) },
                            onNoteUp: { note in appState.releaseVirtualMiniLabKey(note) }
                        )
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(Color(red: 0.065, green: 0.075, blue: 0.098))
            }
        }
        .overlay(alignment: .top) {
            Rectangle().fill(theme.surfaceBorder).frame(height: 1)
        }
    }

    // MARK: Header Bar

    private func dockHeaderBar(console: MiniLabConsoleState) -> some View {
        let octStr = console.octaveOffset >= 0 ? "+\(console.octaveOffset)" : "\(console.octaveOffset)"
        let bankStr = console.padBank2Active
            ? language.text("PAD 9–16 (Patterns)", "PAD 9–16 (パターン)", "PAD 9–16 (Muster)")
            : language.text("PAD 1–8 (Cam / Perf)", "PAD 1–8 (カメラ / 演出)", "PAD 1–8 (Kam / Perf)")

        return HStack(spacing: 10) {
            HStack(spacing: 6) {
                CreoIcon(.devices, size: 12)
                    .foregroundStyle(lnxLink.minilabLeased ? theme.semanticSuccessText : theme.brandPrimary)
                Text("ARTURIA MINILAB mkII")
                    .font(DarkNightFont.chipBold)
                    .foregroundColor(theme.textPrimary)
                Text("BLACK EDITION")
                    .font(DarkNightFont.chip)
                    .foregroundColor(theme.textTertiary)
            }

            HStack(spacing: 5) {
                Circle()
                    .fill(lnxLink.minilabLeased ? theme.semanticSuccessText : theme.textTertiary.opacity(0.5))
                    .frame(width: 6, height: 6)
                Text(
                    lnxLink.minilabLeased
                        ? language.text("lnx: active", "lnx: 実機接続中", "lnx: aktiv")
                        : language.text("Virtual Console", "仮想コンソール", "Virtuelle Konsole")
                )
                .font(DarkNightFont.chip)
                .foregroundColor(lnxLink.minilabLeased ? theme.semanticSuccessText : theme.textSecondary)
            }
            .padding(.horizontal, 7)
            .padding(.vertical, 2)
            .background(Capsule().fill(theme.surfaceBgSubtle))

            Text("OCT \(octStr) · \(bankStr)")
                .font(DarkNightFont.captionNumber)
                .foregroundColor(theme.brandPrimary)

            Spacer(minLength: 8)

            // 25鍵の展開 ⇔ スリム Deck 折りたたみトグル
            if console.dockExpanded {
                Button {
                    appState.miniLabConsole.toggleKeybed()
                } label: {
                    HStack(spacing: 4) {
                        CreoIcon(.pianoKeys, size: 11)
                            .foregroundStyle(console.keybedExpanded ? theme.brandPrimary : theme.textSecondary)
                        Text(
                            console.keybedExpanded
                                ? language.text("Fold 25 Keys", "25鍵を畳む", "25 Tasten einklappen")
                                : language.text("Show 25 Keys", "25鍵を展開", "25 Tasten zeigen")
                        )
                        .font(DarkNightFont.chipBold)
                        .foregroundColor(console.keybedExpanded ? theme.brandPrimary : theme.textSecondary)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(
                        Capsule().fill(console.keybedExpanded ? theme.brandPrimarySubtle : theme.surfaceBgSubtle)
                    )
                    .overlay(
                        Capsule().strokeBorder(
                            console.keybedExpanded ? theme.brandPrimary : theme.surfaceBorder,
                            lineWidth: 1
                        )
                    )
                }
                .buttonStyle(.plain)
                .accessibilityLabel(language.text("Toggle 25-key keyboard", "25鍵表示切替", "25-Tasten-Klaviatur umschalten"))
                .accessibilityAddTraits(console.keybedExpanded ? .isSelected : [])
            }

            Button {
                appState.miniLabConsole.toggleDock()
            } label: {
                CreoIcon(console.dockExpanded ? .chevronDown : .chevronUp, size: 12)
                    .foregroundStyle(theme.textSecondary)
                    .padding(4)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(language.text("Toggle MiniLab console dock", "MiniLabドック開閉", "MiniLab-Dock umschalten"))
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 5)
        .background(Color(red: 0.05, green: 0.058, blue: 0.078))
    }

    // MARK: Upper Control Deck (Left 4 White Buttons + Pitch/Mod Strips | Right 2×8 Encoders + 1×8 RGB Pads)

    private func upperControlDeck(console: MiniLabConsoleState) -> some View {
        HStack(alignment: .top, spacing: 12) {
            leftPerformanceColumn(console: console)
                .frame(width: 146)

            VStack(spacing: 6) {
                encoderRow(isTopRow: true, console: console)
                encoderRow(isTopRow: false, console: console)
                rgbPadRow(console: console)
            }
        }
    }

    private func leftPerformanceColumn(console: MiniLabConsoleState) -> some View {
        VStack(spacing: 7) {
            // 2 × 2 White Rubber Backlit Buttons (Shift, Pad 1-8/9-16, Oct -, Oct +)
            VStack(spacing: 4) {
                HStack(spacing: 4) {
                    whiteFunctionButton(
                        title: "Shift",
                        litIntensity: console.shiftHeld ? 1.0 : 0.0,
                        isToggleSelected: console.shiftHeld
                    ) {
                        appState.miniLabConsole.toggleShift()
                    }
                    whiteFunctionButton(
                        title: "Pad 1-8/9-16",
                        litIntensity: console.padBank2Active ? 1.0 : 0.0,
                        isToggleSelected: console.padBank2Active
                    ) {
                        appState.miniLabConsole.togglePadBank()
                    }
                }
                HStack(spacing: 4) {
                    whiteFunctionButton(
                        title: "Oct -",
                        litIntensity: console.octaveOffset < 0 ? Double(-console.octaveOffset) * 0.5 : 0.0
                    ) {
                        appState.miniLabConsole.stepOctave(-1)
                    }
                    whiteFunctionButton(
                        title: "Oct +",
                        litIntensity: console.octaveOffset > 0 ? Double(console.octaveOffset) * 0.5 : 0.0
                    ) {
                        appState.miniLabConsole.stepOctave(1)
                    }
                }
            }

            // Dual Capacitive Touch Strips (Pitch spring-return | Mod latch)
            HStack(spacing: 10) {
                MiniLabTouchStripView(
                    title: "Pitch",
                    subtitle: "Tension",
                    valueDescription: String(format: "%+.2f (×%.2f)", console.pitchBendBipolar, MiniLabConsoleState.pitchTensionScale(console.pitchBendBipolar)),
                    normalizedTopToBottom: 0.5 - console.pitchBendBipolar * 0.5,
                    accentColor: pitchStripAccentColor(console.pitchBendBipolar),
                    onChanged: { unitTopToBottom in
                        let bipolar = (0.5 - unitTopToBottom) * 2.0
                        virtualPitchOwned = abs(bipolar) > 0.001
                        appState.setVirtualPitchBend(bipolar)
                    },
                    onEnded: {
                        // バネ復帰: 指を離すと中央 0.0 へ戻る
                        virtualPitchOwned = false
                        appState.setVirtualPitchBend(0.0)
                    },
                    onStep: { delta in
                        let next = min(max(console.pitchBendBipolar + Double(delta) * 0.1, -1.0), 1.0)
                        virtualPitchOwned = abs(next) > 0.001
                        appState.setVirtualPitchBend(next)
                    }
                )
                .onDisappear {
                    if virtualPitchOwned {
                        virtualPitchOwned = false
                        appState.setVirtualPitchBend(0.0)
                    }
                }

                MiniLabTouchStripView(
                    title: "Mod",
                    subtitle: "Floor/Fog",
                    valueDescription: "\(Int((console.modStripUnit * 100.0).rounded()))%",
                    normalizedTopToBottom: 1.0 - console.modStripUnit,
                    accentColor: Color(red: 0.22, green: 0.74, blue: 0.97),
                    onChanged: { unitTopToBottom in
                        appState.setVirtualModStrip(1.0 - unitTopToBottom)
                    },
                    onEnded: {},
                    onStep: { delta in
                        let next = min(max(console.modStripUnit + Double(delta) * 0.05, 0.0), 1.0)
                        appState.setVirtualModStrip(next)
                    }
                )
            }
        }
        .padding(7)
        .background(
            RoundedRectangle(cornerRadius: 7)
                .fill(Color(red: 0.085, green: 0.098, blue: 0.128))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 7)
                .strokeBorder(Color.white.opacity(0.08), lineWidth: 1)
        )
    }

    private func whiteFunctionButton(
        title: String,
        litIntensity: Double,
        isToggleSelected: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        let lit = litIntensity > 0.05
        return Button(action: action) {
            Text(title)
                .font(.system(size: 9.5, weight: .semibold))
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .foregroundColor(lit ? Color.black : Color(red: 0.15, green: 0.17, blue: 0.22))
                .frame(maxWidth: .infinity)
                .padding(.vertical, 4)
                .background(
                    RoundedRectangle(cornerRadius: 4)
                        .fill(
                            lit
                                ? Color(red: 1.0, green: 0.95, blue: 0.80)
                                : Color(red: 0.84, green: 0.86, blue: 0.90)
                        )
                )
                .shadow(
                    color: lit ? Color(red: 0.98, green: 0.78, blue: 0.25).opacity(0.55 * litIntensity) : .clear,
                    radius: 5
                )
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(isToggleSelected ? .isSelected : [])
    }

    // MARK: 2 × 8 Endless Encoders

    private func encoderRow(isTopRow: Bool, console: MiniLabConsoleState) -> some View {
        let titles = isTopRow ? Self.topEncoderTitles : Self.bottomEncoderTitles
        return HStack(spacing: 6) {
            ForEach(0..<8, id: \.self) { col in
                let encIdx = isTopRow ? col : (8 + col)
                let shiftRemappedKnobCol: Int? = console.shiftHeld
                    ? (encIdx == 0 ? 7 : (encIdx == 8 ? 6 : nil))
                    : nil
                let targetCol = shiftRemappedKnobCol ?? col
                let displayTitle: String = {
                    if let remapped = shiftRemappedKnobCol {
                        return remapped == 7 ? "1→8 Dimmer*" : "9→7 Reso*"
                    }
                    return titles[col]
                }()
                let knobVal = appState.knobValues[targetCol]
                let overridden = appState.knobOverridden[targetCol]
                let hasPush = (encIdx == 0 || encIdx == 8)
                let isFine = !isTopRow && shiftRemappedKnobCol == nil

                MiniLabEncoderCellView(
                    title: displayTitle,
                    value: knobVal,
                    overridden: overridden && (isTopRow || shiftRemappedKnobCol != nil),
                    isFineTrim: isFine,
                    pushLabel: hasPush ? (encIdx == 0 ? "Release" : "NextPat") : nil,
                    onStep: { ticks in
                        appState.nudgeMiniLabEncoder(index0Based: encIdx, deltaTicks: ticks)
                    },
                    onPush: hasPush ? {
                        appState.triggerMiniLabEncoderPush(index0Based: encIdx)
                    } : nil
                )
            }
        }
    }

    // MARK: 1 × 8 White-Rimmed RGB Backlit Pads

    private func rgbPadRow(console: MiniLabConsoleState) -> some View {
        let bank2 = console.padBank2Active
        return HStack(spacing: 6) {
            ForEach(0..<8, id: \.self) { slot in
                let padNum = bank2 ? (9 + slot) : (1 + slot)
                let subtitle = bank2 ? Self.bank2PadSubtitles[slot] : Self.bank1PadSubtitles[slot]
                let padColor = resolvedPadDisplayColor(slot: slot, bank2: bank2)
                let isPressedNow = console.lastActivePad == (bank2 ? (8 + slot) : slot)

                Button {
                    appState.triggerMiniLabPad(slot0To7: slot)
                } label: {
                    VStack(spacing: 2) {
                        HStack {
                            Text("P\(padNum)")
                                .font(.system(size: 9, weight: .bold, design: .monospaced))
                            Spacer(minLength: 2)
                            Circle()
                                .fill(padColor)
                                .frame(width: 6, height: 6)
                        }
                        Text(subtitle)
                            .font(.system(size: 9.5, weight: .semibold))
                            .lineLimit(1)
                            .minimumScaleFactor(0.8)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .foregroundColor(Color.white.opacity(0.94))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 5)
                    .background(
                        RoundedRectangle(cornerRadius: 5)
                            .fill(Color(red: 0.11, green: 0.13, blue: 0.17))
                            .overlay(
                                RoundedRectangle(cornerRadius: 5)
                                    .fill(padColor.opacity(isPressedNow ? 0.55 : 0.24))
                            )
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 5)
                            .strokeBorder(padColor.opacity(0.92), lineWidth: isPressedNow ? 2.2 : 1.5)
                    )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Pad \(padNum) \(subtitle)")
                .accessibilityAddTraits(
                    ((!bank2 && slot < 4 && appState.activeCameraIndex == slot)
                        || (!bank2 && slot == 4 && appState.isBlackout)
                        || (bank2 && appState.activePatternIndex == slot))
                        ? .isSelected
                        : []
                )
            }
        }
    }

    private func resolvedPadDisplayColor(slot: Int, bank2: Bool) -> Color {
        if !bank2 {
            return slot < appState.padLEDColors.count ? appState.padLEDColors[slot] : .blue
        }
        if appState.activePatternIndex == slot {
            return appState.isBlackout
                ? Color(red: 0.88, green: 0.22, blue: 0.88)
                : Color(red: 0.14, green: 0.88, blue: 0.38)
        }
        return Color(red: 0.14, green: 0.28, blue: 0.52)
    }

    private func pitchStripAccentColor(_ bipolar: Double) -> Color {
        if bipolar > 0.04 {
            return Color(red: 0.32, green: 0.86, blue: 1.0) // Ice-blue swell
        } else if bipolar < -0.04 {
            return Color(red: 0.98, green: 0.44, blue: 0.10) // Deep warm amber duck
        }
        return Color(red: 0.96, green: 0.62, blue: 0.05)
    }
}

// MARK: - Subcomponents: Rotary Endless Encoder, Touch Strip, 25-Key Slim Keybed

private struct MiniLabEncoderCellView: View {
    let title: String
    let value: Double
    let overridden: Bool
    let isFineTrim: Bool
    let pushLabel: String?
    let onStep: (Int) -> Void
    let onPush: (() -> Void)?

    @State private var lastDragY: CGFloat?

    var body: some View {
        let angleDeg = -135.0 + min(max(value, 0.0), 1.0) * 270.0
        let ringColor = overridden
            ? Color(red: 0.96, green: 0.62, blue: 0.12)
            : (isFineTrim ? Color(red: 0.35, green: 0.52, blue: 0.72) : Color(red: 0.22, green: 0.74, blue: 0.97))

        VStack(spacing: 2) {
            ZStack {
                Circle()
                    .fill(Color(red: 0.13, green: 0.15, blue: 0.19))
                    .frame(width: 28, height: 28)
                    .overlay(
                        Circle().strokeBorder(
                            ringColor.opacity(overridden ? 0.95 : 0.45),
                            lineWidth: pushLabel != nil ? 1.8 : 1.2
                        )
                    )

                Rectangle()
                    .fill(Color.white)
                    .frame(width: 2, height: 10)
                    .offset(y: -5)
                    .rotationEffect(.degrees(angleDeg))
            }
            .contentShape(Circle())
            .gesture(
                DragGesture(minimumDistance: 1)
                    .onChanged { g in
                        let prev = lastDragY ?? g.startLocation.y
                        let dy = prev - g.location.y
                        let stepPx: CGFloat = 4.0
                        if abs(dy) >= stepPx {
                            let ticks = Int((dy / stepPx).rounded(.towardZero))
                            if ticks != 0 {
                                onStep(ticks)
                                lastDragY = g.location.y
                            }
                        }
                    }
                    .onEnded { _ in
                        lastDragY = nil
                    }
            )
            .onTapGesture {
                onStep(2)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Encoder \(title)")
            .accessibilityValue("\(Int((value * 100.0).rounded()))%")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: onStep(2)
                case .decrement: onStep(-2)
                @unknown default: break
                }
            }

            Text(title)
                .font(.system(size: 8.5, weight: .medium))
                .foregroundColor(Color.white.opacity(isFineTrim ? 0.62 : 0.86))
                .lineLimit(1)
                .minimumScaleFactor(0.75)

            HStack(spacing: 3) {
                Text("\(Int((value * 100.0).rounded()))%")
                    .font(.system(size: 8.5, weight: .regular, design: .monospaced))
                    .foregroundColor(ringColor)

                if let pushLabel, let onPush {
                    Button(action: onPush) {
                        Text(pushLabel)
                            .font(.system(size: 7.5, weight: .bold))
                            .foregroundColor(Color.white.opacity(0.88))
                            .padding(.horizontal, 4)
                            .padding(.vertical, 1)
                            .background(Capsule().fill(Color.white.opacity(0.14)))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 3)
        .background(
            RoundedRectangle(cornerRadius: 5)
                .fill(Color(red: 0.085, green: 0.098, blue: 0.128))
        )
    }
}

private struct MiniLabTouchStripView: View {
    let title: String
    let subtitle: String
    let valueDescription: String
    let normalizedTopToBottom: Double
    let accentColor: Color
    let onChanged: (Double) -> Void
    let onEnded: () -> Void
    let onStep: (Int) -> Void

    var body: some View {
        VStack(spacing: 3) {
            GeometryReader { geo in
                let h = max(geo.size.height, 1)
                let y = CGFloat(min(max(normalizedTopToBottom, 0.0), 1.0)) * (h - 6)

                ZStack(alignment: .top) {
                    RoundedRectangle(cornerRadius: 4)
                        .fill(Color(red: 0.05, green: 0.06, blue: 0.08))
                        .overlay(
                            RoundedRectangle(cornerRadius: 4)
                                .strokeBorder(Color.white.opacity(0.14), lineWidth: 1)
                        )

                    RoundedRectangle(cornerRadius: 2)
                        .fill(accentColor)
                        .frame(height: 6)
                        .padding(.horizontal, 2)
                        .offset(y: y)
                        .shadow(color: accentColor.opacity(0.7), radius: 3)
                }
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { g in
                            let ratio = Double(min(max(g.location.y / h, 0.0), 1.0))
                            onChanged(ratio)
                        }
                        .onEnded { _ in
                            onEnded()
                        }
                )
            }
            .frame(width: 24, height: 74)

            Text(title)
                .font(.system(size: 8.5, weight: .bold))
                .foregroundColor(Color.white.opacity(0.88))
            Text(subtitle)
                .font(.system(size: 7.5))
                .foregroundColor(Color.white.opacity(0.55))
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(title) \(subtitle)")
        .accessibilityValue(valueDescription)
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: onStep(1)
            case .decrement: onStep(-1)
            @unknown default: break
            }
        }
    }
}

private struct MiniLab25KeybedView: View {
    let console: MiniLabConsoleState
    let onNoteDown: (UInt8) -> Void
    let onNoteUp: (UInt8) -> Void

    @State private var mousePressedNote: UInt8?

    var body: some View {
        let baseNote = console.baseMidiNote
        let whiteOffsets: [Int] = (0..<MiniLabConsoleState.keyCount).filter {
            !MiniLabConsoleState.isBlackKey(offsetIn25: $0)
        }
        let blackOffsets: [Int] = (0..<MiniLabConsoleState.keyCount).filter {
            MiniLabConsoleState.isBlackKey(offsetIn25: $0)
        }

        HStack(spacing: 6) {
            // Left Black Edition End Cheek
            RoundedRectangle(cornerRadius: 4)
                .fill(Color(red: 0.09, green: 0.095, blue: 0.115))
                .frame(width: 14, height: 66)

            GeometryReader { geo in
                let totalW = max(geo.size.width, 150)
                let whiteW = totalW / CGFloat(MiniLabConsoleState.whiteKeyCount)
                let blackW = whiteW * 0.62

                ZStack(alignment: .topLeading) {
                    // 15 White Keys
                    HStack(spacing: 1.5) {
                        ForEach(Array(whiteOffsets.enumerated()), id: \.offset) { _, offset in
                            let midiNote = baseNote &+ UInt8(offset)
                            let isHeld = console.heldMidiNotes.contains(midiNote)
                            let isOctaveC = (offset % 12) == 0
                            let octNum = Int(midiNote) / 12 - 1

                            ZStack(alignment: .bottom) {
                                RoundedRectangle(cornerRadius: 3)
                                    .fill(
                                        isHeld
                                            ? Color(red: 0.98, green: 0.78, blue: 0.28)
                                            : Color(red: 0.91, green: 0.93, blue: 0.96)
                                    )
                                if isOctaveC {
                                    Text("C\(octNum)")
                                        .font(.system(size: 8.5, weight: .bold, design: .monospaced))
                                        .foregroundColor(Color.black.opacity(0.65))
                                        .padding(.bottom, 3)
                                }
                            }
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .contentShape(Rectangle())
                            .gesture(
                                DragGesture(minimumDistance: 0)
                                    .onChanged { _ in
                                        if mousePressedNote != midiNote {
                                            if let prev = mousePressedNote {
                                                onNoteUp(prev)
                                            }
                                            mousePressedNote = midiNote
                                            onNoteDown(midiNote)
                                        }
                                    }
                                    .onEnded { _ in
                                        if let prev = mousePressedNote {
                                            onNoteUp(prev)
                                            mousePressedNote = nil
                                        }
                                    }
                            )
                            .accessibilityElement(children: .ignore)
                            .accessibilityLabel("Key \(MiniLabConsoleState.midiNoteName(midiNote))")
                            .accessibilityValue(isHeld ? "Pressed" : "Released")
                            .accessibilityAddTraits(.isButton)
                            .accessibilityAction {
                                onNoteDown(midiNote)
                                onNoteUp(midiNote)
                            }
                        }
                    }

                    // 10 Black Keys (hit-testing & gesture attached BEFORE leading position shift so hit rect matches visual rect)
                    ForEach(blackOffsets, id: \.self) { offset in
                        if let leftWhiteIdx = MiniLabConsoleState.blackKeyLeftWhiteIndex(offsetIn25: offset) {
                            let midiNote = baseNote &+ UInt8(offset)
                            let isHeld = console.heldMidiNotes.contains(midiNote)
                            let xPos = CGFloat(leftWhiteIdx + 1) * whiteW - blackW * 0.5

                            RoundedRectangle(cornerRadius: 2.5)
                                .fill(
                                    isHeld
                                        ? Color(red: 0.22, green: 0.74, blue: 0.97)
                                        : Color(red: 0.08, green: 0.09, blue: 0.12)
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 2.5)
                                        .strokeBorder(Color.white.opacity(0.18), lineWidth: 0.8)
                                )
                                .frame(width: blackW, height: 41)
                                .contentShape(Rectangle())
                                .gesture(
                                    DragGesture(minimumDistance: 0)
                                        .onChanged { _ in
                                            if mousePressedNote != midiNote {
                                                if let prev = mousePressedNote {
                                                    onNoteUp(prev)
                                                }
                                                mousePressedNote = midiNote
                                                onNoteDown(midiNote)
                                            }
                                        }
                                        .onEnded { _ in
                                            if let prev = mousePressedNote {
                                                onNoteUp(prev)
                                                mousePressedNote = nil
                                            }
                                        }
                                )
                                .accessibilityElement(children: .ignore)
                                .accessibilityLabel("Key \(MiniLabConsoleState.midiNoteName(midiNote))")
                                .accessibilityValue(isHeld ? "Pressed" : "Released")
                                .accessibilityAddTraits(.isButton)
                                .accessibilityAction {
                                    onNoteDown(midiNote)
                                    onNoteUp(midiNote)
                                }
                                .padding(.leading, max(xPos, 0))
                        }
                    }
                }
            }
            .frame(height: 66)

            // Right Black Edition End Cheek
            RoundedRectangle(cornerRadius: 4)
                .fill(Color(red: 0.09, green: 0.095, blue: 0.115))
                .frame(width: 14, height: 66)
        }
        .onDisappear {
            if let prev = mousePressedNote {
                onNoteUp(prev)
                mousePressedNote = nil
            }
        }
    }
}
