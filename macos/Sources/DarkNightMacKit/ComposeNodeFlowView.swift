// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-002)
// 1stView (Compose): 構図 X の直交 Node Flow キャンバス (8pt 格子・6pt 円弧ベンド直交配線・静止起動)

import CreoUI
import SwiftUI

public struct ComposeNodeFlowView: View {
    @Environment(\.appLanguage) private var language
    @Environment(\.creoTheme) private var theme
    @ObservedObject public var appState: DarkNightAppState
    @ObservedObject public var fieldLink: DarkNightFieldLink

    public static let quickCues: [(kind: String, title: String)] = [
        ("drop", "Drop"),
        ("build", "Build"),
        ("break", "Break"),
        ("pulse", "Pulse"),
    ]

    public init(appState: DarkNightAppState, fieldLink: DarkNightFieldLink) {
        self.appState = appState
        self.fieldLink = fieldLink
    }

    public var body: some View {
        let input = appState.makeComposeFlowInput()
        let layout = ComposeFlowLayoutMath.layout(input)

        GeometryReader { geo in
            ScrollView([.horizontal, .vertical]) {
                ZStack(alignment: .topLeading) {
                    cableCanvas(layout)
                        .frame(width: layout.canvasSize.width, height: layout.canvasSize.height)
                        .allowsHitTesting(false)

                    ForEach(layout.cards) { card in
                        cardView(card, input: input)
                            .offset(x: card.rect.minX, y: card.rect.minY)
                    }
                }
                .frame(
                    minWidth: max(layout.canvasSize.width, geo.size.width),
                    minHeight: max(layout.canvasSize.height, geo.size.height),
                    alignment: .topLeading
                )
            }
        }
        .background(Rectangle().fill(theme.surfaceBgBase))
        .overlay(Rectangle().strokeBorder(theme.surfaceBorder, lineWidth: 1).allowsHitTesting(false))
    }

    // MARK: - 背景単一 Canvas (全直交ケーブル + ポート端子を一括描画)

    private func cableCanvas(_ layout: ComposeFlowLayout) -> some View {
        Canvas { context, _ in
            for cable in layout.cables {
                let cgPath = FlowCableRouter.path(for: cable.points)
                let path = Path(cgPath)
                let strokeColor = cableColor(for: cable)
                let lineWidth: CGFloat = cable.energized ? 2.0 : 1.25
                context.stroke(
                    path,
                    with: .color(strokeColor),
                    style: StrokeStyle(lineWidth: lineWidth, lineCap: .round, lineJoin: .round)
                )

                if let first = cable.points.first {
                    let dot = CGRect(x: first.x - 2.5, y: first.y - 2.5, width: 5, height: 5)
                    context.fill(Path(ellipseIn: dot), with: .color(strokeColor))
                }
                if let last = cable.points.last {
                    let dot = CGRect(x: last.x - 2.5, y: last.y - 2.5, width: 5, height: 5)
                    context.fill(Path(ellipseIn: dot), with: .color(strokeColor))
                }
            }
        }
    }

    private func cableColor(for cable: ComposeCableFrame) -> Color {
        switch cable.semantic {
        case .visionLight:
            return cable.energized ? theme.brandPrimary.opacity(0.88) : theme.textTertiary.opacity(0.35)
        case .visionCamera:
            return cable.energized ? theme.brandSecondary.opacity(0.88) : theme.textTertiary.opacity(0.35)
        case .soundStem(let part):
            return cable.energized ? part.accentColor.opacity(0.9) : part.accentColor.opacity(0.28)
        }
    }

    // MARK: - 各ノードカード (個体 = 角丸)

    @ViewBuilder
    private func cardView(_ card: ComposeCardFrame, input: ComposeFlowInput) -> some View {
        switch card.id {
        case .ceilingGrid:
            spatialSourceCard(
                card: card,
                icon: .faders,
                title: language.text("Ceiling Grid", "天井グリッド", "Deckenraster"),
                badge: "112 HDR",
                detail: "Ceil \(input.ceilingPct)% · Dens \(input.densityPct)% · Acc \(input.accentPct)%",
                barRatio: Double(input.ceilingPct) / 100.0,
                accent: theme.brandPrimary
            )
        case .floorAndFog:
            spatialSourceCard(
                card: card,
                icon: .compass,
                title: language.text("Floor & Fog", "床面反射・空間霧", "Boden & Nebel"),
                badge: "Bunker",
                detail: input.blackout
                    ? "BLACKOUT"
                    : "Floor \(input.floorPct)% · Dimmer \(Int((appState.knobValues[7] * 100).rounded()))%",
                barRatio: input.blackout ? 0.0 : Double(input.floorPct) / 100.0,
                accent: theme.brandPrimary
            )
        case .pattern:
            patternSourceCard(card: card, input: input)
        case .cameraRig:
            cameraSourceCard(card: card, input: input)
        case .visionLight:
            visionBusCard(card: card, isCamera: false, input: input)
        case .visionCamera:
            visionBusCard(card: card, isCamera: true, input: input)
        case .soundStem(let part):
            soundPeerCard(card: card, part: part, stem: input.ssot.stems[part])
        case .fieldSSOT:
            fieldSSOTCard(card: card, input: input)
        }
    }

    private func selectNode(_ id: ComposeNodeID) {
        appState.selectedComposeNode = id
        appState.shell.openInspector()
    }

    private func spatialSourceCard(
        card: ComposeCardFrame,
        icon: CreoIconName,
        title: String,
        badge: String,
        detail: String,
        barRatio: Double,
        accent: Color
    ) -> some View {
        let shape = RoundedRectangle(cornerRadius: CreoUITokens.radiusM)
        return Button {
            selectNode(card.id)
        } label: {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    CreoIcon(icon, size: 14)
                        .foregroundStyle(card.isSelected ? theme.brandPrimary : theme.textSecondary)
                    Text(title)
                        .font(DarkNightFont.deskHeading)
                        .foregroundColor(theme.textPrimary)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    Text(badge)
                        .font(DarkNightFont.chipBold)
                        .foregroundColor(theme.textTertiary)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgBase))
                }
                Text(detail)
                    .font(DarkNightFont.deskNumber)
                    .foregroundColor(theme.textSecondary)
                    .lineLimit(1)
                GeometryReader { geo in
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: 2).fill(theme.surfaceBgBase)
                        RoundedRectangle(cornerRadius: 2)
                            .fill(accent.opacity(0.85))
                            .frame(width: geo.size.width * CGFloat(min(max(barRatio, 0), 1)))
                    }
                }
                .frame(height: 5)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .frame(width: card.rect.width, height: card.rect.height, alignment: .topLeading)
            .background(shape.fill(theme.surfaceSurface))
            .overlay(
                shape.strokeBorder(
                    card.isSelected ? theme.brandPrimary : theme.surfaceBorder,
                    lineWidth: card.isSelected ? 2 : 1
                )
            )
            .contentShape(shape)
        }
        .buttonStyle(.plain)
    }

    private func patternSourceCard(card: ComposeCardFrame, input: ComposeFlowInput) -> some View {
        let shape = RoundedRectangle(cornerRadius: CreoUITokens.radiusM)
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                CreoIcon(.code, size: 14)
                    .foregroundStyle(card.isSelected ? theme.brandPrimary : theme.textSecondary)
                Text(language.text("Pattern (Luau)", "パターン (Luau)", "Muster (Luau)"))
                    .font(DarkNightFont.deskHeading)
                    .foregroundColor(theme.textPrimary)
                Spacer(minLength: 4)
                Button {
                    appState.stepPattern(delta: -1)
                } label: {
                    CreoIcon(.chevronLeft, size: 11)
                        .foregroundStyle(theme.textSecondary)
                        .frame(width: 18, height: 18)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(language.text("Previous Pattern", "前のパターン", "Vorheriges Muster"))
                Button {
                    appState.stepPattern(delta: 1)
                } label: {
                    CreoIcon(.chevronRight, size: 11)
                        .foregroundStyle(theme.textSecondary)
                        .frame(width: 18, height: 18)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(language.text("Next Pattern", "次のパターン", "Nächstes Muster"))
            }
            HStack(spacing: 6) {
                Text(input.patternTitle)
                    .font(DarkNightFont.deskBody.weight(.medium))
                    .foregroundColor(theme.brandPrimary)
                    .lineLimit(1)
                Spacer(minLength: 0)
                Button(appState.activePatternIndex < 0 ? "Origin" : "Bypass") {
                    if appState.activePatternIndex < 0 {
                        appState.selectPattern(0)
                    } else {
                        appState.selectPattern(nil)
                    }
                }
                .font(DarkNightFont.chipBold)
                .buttonStyle(.plain)
                .foregroundColor(appState.activePatternIndex < 0 ? theme.brandPrimary : theme.textTertiary)
                .padding(.horizontal, 5)
                .padding(.vertical, 2)
                .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgBase))
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .frame(width: card.rect.width, height: card.rect.height, alignment: .topLeading)
        .background(shape.fill(theme.surfaceSurface))
        .overlay(
            shape.strokeBorder(
                card.isSelected ? theme.brandPrimary : theme.surfaceBorder,
                lineWidth: card.isSelected ? 2 : 1
            )
        )
        .contentShape(shape)
        .onTapGesture { selectNode(card.id) }
    }

    private func cameraSourceCard(card: ComposeCardFrame, input: ComposeFlowInput) -> some View {
        let shape = RoundedRectangle(cornerRadius: CreoUITokens.radiusM)
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                CreoIcon(.crosshair, size: 14)
                    .foregroundStyle(card.isSelected ? theme.brandSecondary : theme.textSecondary)
                Text(language.text("Camera Rig", "カメラリグ", "Kamera-Rig"))
                    .font(DarkNightFont.deskHeading)
                    .foregroundColor(theme.textPrimary)
                Spacer(minLength: 4)
                Text(input.cameraRig.uppercased())
                    .font(DarkNightFont.chipBold)
                    .foregroundColor(theme.brandSecondary)
            }
            HStack(spacing: 4) {
                ForEach(NightEngineBridge.cameraRigs, id: \.self) { rig in
                    let active = input.cameraRig == rig
                    Button {
                        appState.selectCameraRig(rig)
                        selectNode(.cameraRig)
                    } label: {
                        Text(rig)
                            .font(DarkNightFont.chipBold)
                            .foregroundColor(active ? theme.brandSecondary : theme.textSecondary)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 3)
                            .background(
                                RoundedRectangle(cornerRadius: CreoUITokens.radiusXs)
                                    .fill(active ? theme.brandSecondarySubtle : theme.surfaceBgBase)
                            )
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .frame(width: card.rect.width, height: card.rect.height, alignment: .topLeading)
        .background(shape.fill(theme.surfaceSurface))
        .overlay(
            shape.strokeBorder(
                card.isSelected ? theme.brandSecondary : theme.surfaceBorder,
                lineWidth: card.isSelected ? 2 : 1
            )
        )
        .contentShape(shape)
        .onTapGesture { selectNode(card.id) }
    }

    private func visionBusCard(card: ComposeCardFrame, isCamera: Bool, input: ComposeFlowInput) -> some View {
        let shape = RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
        let slotName = isCamera ? "vision.camera" : "vision.light"
        let rev = isCamera ? input.ssot.camera?.rev : input.ssot.light?.rev
        let summary: String = {
            if isCamera {
                let rig = input.ssot.camera?.rig ?? input.cameraRig
                return "rig: \(rig)"
            } else if let light = input.ssot.light {
                if light.blackout { return "BLACKOUT" }
                if light.released {
                    return language.text("Released (Auto)", "解放 (共鳴)", "Freigegeben")
                }
                let c = light.ceiling.map { String(format: "%.2f", $0) } ?? "–"
                let f = light.floor.map { "\(Int(($0 * 100).rounded()))%" } ?? "–"
                return "ceil \(c) · floor \(f)"
            } else {
                return input.blackout
                    ? "BLACKOUT"
                    : (input.released ? language.text("Standby (Auto)", "待機 (共鳴)", "Bereit") : "Override")
            }
        }()

        return Button {
            selectNode(card.id)
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 5) {
                    CreoIcon(isCamera ? .eye : .sparkles, size: 12)
                        .foregroundStyle(isCamera ? theme.brandSecondary : theme.brandPrimary)
                    Text(slotName)
                        .font(DarkNightFont.chipBold)
                        .foregroundColor(theme.textSecondary)
                    Spacer(minLength: 0)
                    Text(rev.map { "rev \($0)" } ?? "DarkNight")
                        .font(DarkNightFont.chip)
                        .foregroundColor(theme.textTertiary)
                }
                Text(summary)
                    .font(DarkNightFont.deskBody.weight(.semibold))
                    .foregroundColor(theme.textPrimary)
                    .lineLimit(1)
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 6)
            .frame(width: card.rect.width, height: card.rect.height, alignment: .topLeading)
            .background(shape.fill(theme.surfaceSurface))
            .overlay(
                shape.strokeBorder(
                    card.isSelected
                        ? theme.brandPrimary
                        : (isCamera ? theme.brandSecondary : theme.brandPrimary).opacity(input.fieldConnected ? 0.8 : 0.35),
                    lineWidth: card.isSelected ? 2 : 1
                )
            )
            .contentShape(shape)
        }
        .buttonStyle(.plain)
    }

    private func soundPeerCard(card: ComposeCardFrame, part: BandPart, stem: SoundStemPayload?) -> some View {
        let shape = RoundedRectangle(cornerRadius: CreoUITokens.radiusS)
        let level = CGFloat(stem?.level ?? 0)
        let peak = CGFloat(stem?.peak ?? 0)
        let activeName = stem?.active ?? language.text("Idle", "無音待機", "Ruhe")

        return Button {
            selectNode(card.id)
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 5) {
                    CreoIcon(part.creoIcon, size: 11)
                        .foregroundStyle(part.accentColor)
                    Text(part.shortTitle)
                        .font(DarkNightFont.chipBold)
                        .foregroundColor(part.accentColor)
                        .frame(width: 28, alignment: .leading)
                    Text(activeName)
                        .font(DarkNightFont.deskCaption.weight(.medium))
                        .foregroundColor(stem != nil ? theme.textPrimary : theme.textTertiary)
                        .lineLimit(1)
                    Spacer(minLength: 2)
                    if stem?.muted == true {
                        Text("M")
                            .font(DarkNightFont.chipBold)
                            .foregroundColor(theme.semanticWarningText)
                    }
                    Text("\(stem?.voices ?? 0)v")
                        .font(DarkNightFont.chip)
                        .foregroundColor(theme.textTertiary)
                }
                GeometryReader { geo in
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: 2).fill(theme.surfaceBgBase)
                        RoundedRectangle(cornerRadius: 2)
                            .fill(part.accentColor.opacity(stem?.muted == true ? 0.3 : 0.85))
                            .frame(width: geo.size.width * min(max(level, 0), 1))
                        Rectangle()
                            .fill(theme.textSecondary)
                            .frame(width: 1)
                            .offset(x: geo.size.width * min(max(peak, 0), 1))
                    }
                }
                .frame(height: 5)
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 6)
            .frame(width: card.rect.width, height: card.rect.height, alignment: .topLeading)
            .background(shape.fill(theme.surfaceSurface))
            .overlay(
                shape.strokeBorder(
                    card.isSelected ? part.accentColor : theme.surfaceBorder,
                    lineWidth: card.isSelected ? 2 : 1
                )
            )
            .contentShape(shape)
        }
        .buttonStyle(.plain)
    }

    private func fieldSSOTCard(card: ComposeCardFrame, input: ComposeFlowInput) -> some View {
        let shape = RoundedRectangle(cornerRadius: CreoUITokens.radiusM)
        let ssot = input.ssot

        return VStack(alignment: .leading, spacing: 7) {
            HStack(spacing: 5) {
                CreoIcon(.plugsConnected, size: 13)
                    .foregroundStyle(theme.brandPrimary)
                Text("FIELD")
                    .font(DarkNightFont.chipBold)
                    .foregroundColor(theme.brandPrimary)
                Text(input.fieldTarget)
                    .font(DarkNightFont.deskHeading)
                    .foregroundColor(theme.textPrimary)
                    .lineLimit(1)
                Spacer(minLength: 0)
                Text(input.fieldScope.badgeTitle(in: language))
                    .font(DarkNightFont.chip)
                    .foregroundColor(input.fieldScope.isHubPublishable ? theme.semanticWarningText : theme.textSecondary)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgBase))
            }

            HStack(spacing: 5) {
                Circle()
                    .fill(input.fieldConnected ? theme.semanticSuccessText : theme.textTertiary.opacity(0.45))
                    .frame(width: 7, height: 7)
                Text(input.fieldConnected
                    ? language.text("Connected (Principal SSOT)", "接続中 (Principal SSOT)", "Verbunden (Principal SSOT)")
                    : language.text("Waiting for club-field…", "club-field 待機中…", "Wartet auf club-field…"))
                    .font(DarkNightFont.chip)
                    .foregroundColor(input.fieldConnected ? theme.semanticSuccessText : theme.textTertiary)
            }

            Divider()

            VStack(alignment: .leading, spacing: 4) {
                Text(pulseText(ssot.pulse))
                    .font(DarkNightFont.deskNumber.weight(.semibold))
                    .foregroundColor(theme.textPrimary)
                Text(String(
                    format: "Energy RMS %.0f%% · Peak %.0f%%",
                    ssot.synthesizedEnergyRMS * 100.0,
                    ssot.synthesizedEnergyPeak * 100.0
                ))
                .font(DarkNightFont.chip)
                .foregroundColor(theme.textSecondary)

                HStack(spacing: 8) {
                    slotPresencePill("CAM", present: ssot.camera != nil)
                    slotPresencePill("LIGHT", present: ssot.light != nil)
                    slotPresencePill("STEMS \(ssot.stems.count)/4", present: !ssot.stems.isEmpty)
                }
            }

            Text(cueText(ssot.cue))
                .font(DarkNightFont.chip)
                .foregroundColor(theme.textTertiary)
                .lineLimit(1)

            Spacer(minLength: 0)

            HStack(spacing: 4) {
                ForEach(Self.quickCues, id: \.kind) { cue in
                    Button {
                        appState.sendCue(cue.kind)
                    } label: {
                        Text(cue.title)
                            .font(DarkNightFont.chipBold)
                            .foregroundColor(input.fieldConnected ? theme.textPrimary : theme.textTertiary)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 4)
                            .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgBase))
                    }
                    .buttonStyle(.plain)
                    .disabled(!input.fieldConnected)
                }
            }
        }
        .padding(10)
        .frame(width: card.rect.width, height: card.rect.height, alignment: .topLeading)
        .background(shape.fill(theme.surfaceSurface))
        .overlay(
            shape.strokeBorder(
                card.isSelected ? theme.brandPrimary : theme.brandPrimary.opacity(0.75),
                lineWidth: 2
            )
        )
        .shadow(color: .black.opacity(0.24), radius: 3, y: 2)
        .contentShape(shape)
        .onTapGesture { selectNode(.fieldSSOT) }
    }

    private func slotPresencePill(_ title: String, present: Bool) -> some View {
        Text(title)
            .font(DarkNightFont.chipBold)
            .foregroundColor(present ? theme.brandSecondary : theme.textTertiary.opacity(0.6))
            .padding(.horizontal, 5)
            .padding(.vertical, 1)
            .background(RoundedRectangle(cornerRadius: CreoUITokens.radiusXs).fill(theme.surfaceBgBase))
    }

    private func pulseText(_ pulse: FieldPulsePayload?) -> String {
        guard let pulse else { return "BPM – · ■ Standby" }
        let bpm = pulse.bpm.map { String(format: "%.1f", $0) } ?? "–"
        let state = pulse.playing ? "▶ Playing" : "■ Stopped"
        return "BPM \(bpm) · \(state)"
    }

    private func cueText(_ cue: FieldCueEvent?) -> String {
        guard let cue else { return "Cue: –" }
        let sender = cue.label.map { " · \($0)" } ?? ""
        return "Cue #\(cue.seq) \(cue.kind)\(sender)"
    }
}
