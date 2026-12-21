// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-002)
// 構図 X: Compose Center Node Flow の純粋 8pt 格子レイアウト導出

import CoreGraphics
import CreoUI
import Foundation

public enum ComposeNodeID: Hashable, Equatable, Sendable {
    case ceilingGrid
    case floorAndFog
    case pattern
    case cameraRig
    case visionLight
    case visionCamera
    case soundStem(BandPart)
    case fieldSSOT

    public var creoIcon: CreoIconName {
        switch self {
        case .ceilingGrid: return .faders
        case .floorAndFog: return .compass
        case .pattern: return .code
        case .cameraRig: return .crosshair
        case .visionLight: return .sparkles
        case .visionCamera: return .eye
        case .soundStem(let part): return part.creoIcon
        case .fieldSSOT: return .plugsConnected
        }
    }

    public var key: String {
        switch self {
        case .ceilingGrid: return "rig.ceiling"
        case .floorAndFog: return "rig.floor"
        case .pattern: return "rig.pattern"
        case .cameraRig: return "rig.camera"
        case .visionLight: return "vision.light"
        case .visionCamera: return "vision.camera"
        case .soundStem(let part): return part.slotName
        case .fieldSSOT: return "field.ssot"
        }
    }
}

public enum ComposeCableSemantic: Equatable, Sendable {
    case visionLight
    case visionCamera
    case soundStem(BandPart)
}

public struct ComposeCardFrame: Equatable, Identifiable, Sendable {
    public let id: ComposeNodeID
    public let rect: CGRect
    public let isSelected: Bool
    public let isActive: Bool
}

public struct ComposeCableFrame: Equatable, Identifiable, Sendable {
    public let id: ComposeCableID
    public let from: ComposeNodeID
    public let to: ComposeNodeID
    public let points: [CGPoint]
    public let semantic: ComposeCableSemantic
    public let energized: Bool
}

public struct ComposeFlowInput: Equatable, Sendable {
    public var ceilingPct: Int
    public var densityPct: Int
    public var accentPct: Int
    public var floorPct: Int
    public var patternTitle: String
    public var cameraRig: String
    public var blackout: Bool
    public var released: Bool
    public var fieldTarget: String
    public var fieldScope: ClubFieldScope
    public var fieldConnected: Bool
    public var ssot: FieldSSOTSnapshot
    public var selectedNode: ComposeNodeID?

    public init(
        ceilingPct: Int,
        densityPct: Int,
        accentPct: Int,
        floorPct: Int,
        patternTitle: String,
        cameraRig: String,
        blackout: Bool,
        released: Bool,
        fieldTarget: String,
        fieldScope: ClubFieldScope,
        fieldConnected: Bool,
        ssot: FieldSSOTSnapshot,
        selectedNode: ComposeNodeID?
    ) {
        self.ceilingPct = ceilingPct
        self.densityPct = densityPct
        self.accentPct = accentPct
        self.floorPct = floorPct
        self.patternTitle = patternTitle
        self.cameraRig = cameraRig
        self.blackout = blackout
        self.released = released
        self.fieldTarget = fieldTarget
        self.fieldScope = fieldScope
        self.fieldConnected = fieldConnected
        self.ssot = ssot
        self.selectedNode = selectedNode
    }
}

public struct ComposeFlowLayout: Equatable, Sendable {
    public let canvasSize: CGSize
    public let cards: [ComposeCardFrame]
    public let cables: [ComposeCableFrame]
}

public enum ComposeFlowLayoutMath {
    public static let marginX: CGFloat = 24
    public static let marginY: CGFloat = 24
    public static let col0Width: CGFloat = 224
    public static let col1Width: CGFloat = 208
    public static let col2Width: CGFloat = 248

    public static let sourceCardHeight: CGFloat = 80
    public static let sourceGap: CGFloat = 16

    public static let visionBusHeight: CGFloat = 64
    public static let stemCardHeight: CGFloat = 48
    public static let stemGap: CGFloat = 8

    public static let fieldCardHeight: CGFloat = 256

    private static func snap8(_ value: CGFloat) -> CGFloat {
        (value / 8.0).rounded() * 8.0
    }

    public static func layout(_ input: ComposeFlowInput) -> ComposeFlowLayout {
        // 列 0: DarkNight 自身の 4 空間ソースコンテナ (8pt 格子)
        let col0X = marginX
        let ceilingY = marginY
        let floorY = ceilingY + sourceCardHeight + sourceGap
        let patternY = floorY + sourceCardHeight + sourceGap
        let cameraY = patternY + sourceCardHeight + sourceGap

        let ceilingRect = CGRect(x: col0X, y: ceilingY, width: col0Width, height: sourceCardHeight)
        let floorRect = CGRect(x: col0X, y: floorY, width: col0Width, height: sourceCardHeight)
        let patternRect = CGRect(x: col0X, y: patternY, width: col0Width, height: sourceCardHeight)
        let cameraRect = CGRect(x: col0X, y: cameraY, width: col0Width, height: sourceCardHeight)

        // 列 1 の Y 座標 (上段: vision.light / vision.camera、下段: Ladyland Sound 4 Stems ピア流入)
        let visionLightY = marginY + 16
        let visionCameraY = visionLightY + visionBusHeight + 16
        let stemsStartY = visionCameraY + visionBusHeight + 24

        // ダクト 0 配線要求 (列0 -> 列1)
        let lightInTopY = visionLightY + 16
        let lightInMidY = visionLightY + 32
        let lightInBotY = visionLightY + 48
        let camInY = visionCameraY + 32

        let duct0Reqs: [FlowCableRouter.LaneRequest] = [
            .init(id: ComposeCableID("ceiling->light"), entryY: ceilingRect.midY, exitY: lightInTopY),
            .init(id: ComposeCableID("floor->light"), entryY: floorRect.midY, exitY: lightInMidY),
            .init(id: ComposeCableID("pattern->light"), entryY: patternRect.midY, exitY: lightInBotY),
            .init(id: ComposeCableID("camera->vision.camera"), entryY: cameraRect.midY, exitY: camInY),
        ]
        let (duct0Lanes, duct0Count) = FlowCableRouter.assignLanes(duct0Reqs)
        let duct0MinX = col0X + col0Width
        let duct0W = FlowCableRouter.ductWidth(laneCount: duct0Count)

        let col1X = duct0MinX + duct0W
        let visionLightRect = CGRect(x: col1X, y: visionLightY, width: col1Width, height: visionBusHeight)
        let visionCameraRect = CGRect(x: col1X, y: visionCameraY, width: col1Width, height: visionBusHeight)

        var stemRects: [(BandPart, CGRect)] = []
        for (idx, part) in BandPart.allCases.enumerated() {
            let y = stemsStartY + CGFloat(idx) * (stemCardHeight + stemGap)
            stemRects.append((part, CGRect(x: col1X, y: y, width: col1Width, height: stemCardHeight)))
        }

        let col1Bottom = stemRects.last?.1.maxY ?? visionCameraRect.maxY
        let col0Bottom = cameraRect.maxY
        let contentHeight = max(col0Bottom, col1Bottom) + marginY

        // 列 2: 右端 FIELD SSOT 合流カード (全体を束ねる重心に 8pt スナップ配置)
        let fieldY = max(marginY, snap8((contentHeight - fieldCardHeight) * 0.5))

        // ダクト 1 配線要求 (列1 の 6 本 -> 列2 FIELD の 6 入力ポート、8pt ピッチ整列)
        let fieldPortBaseY = fieldY + 48
        let fieldPortStep: CGFloat = 28

        var duct1Reqs: [FlowCableRouter.LaneRequest] = [
            .init(id: ComposeCableID("vision.light->field"), entryY: visionLightRect.midY, exitY: fieldPortBaseY),
            .init(id: ComposeCableID("vision.camera->field"), entryY: visionCameraRect.midY, exitY: fieldPortBaseY + fieldPortStep),
        ]
        for (idx, (part, rect)) in stemRects.enumerated() {
            let portY = fieldPortBaseY + CGFloat(idx + 2) * fieldPortStep
            duct1Reqs.append(.init(
                id: ComposeCableID("\(part.slotName)->field"),
                entryY: rect.midY,
                exitY: portY
            ))
        }
        let (duct1Lanes, duct1Count) = FlowCableRouter.assignLanes(duct1Reqs)
        let duct1MinX = col1X + col1Width
        let duct1W = FlowCableRouter.ductWidth(laneCount: duct1Count)

        let col2X = duct1MinX + duct1W
        let fieldRect = CGRect(x: col2X, y: fieldY, width: col2Width, height: fieldCardHeight)

        // カード一覧の組み立て
        var cards: [ComposeCardFrame] = [
            ComposeCardFrame(
                id: .ceilingGrid,
                rect: ceilingRect,
                isSelected: input.selectedNode == .ceilingGrid,
                isActive: !input.blackout
            ),
            ComposeCardFrame(
                id: .floorAndFog,
                rect: floorRect,
                isSelected: input.selectedNode == .floorAndFog,
                isActive: !input.blackout
            ),
            ComposeCardFrame(
                id: .pattern,
                rect: patternRect,
                isSelected: input.selectedNode == .pattern,
                isActive: true
            ),
            ComposeCardFrame(
                id: .cameraRig,
                rect: cameraRect,
                isSelected: input.selectedNode == .cameraRig,
                isActive: true
            ),
            ComposeCardFrame(
                id: .visionLight,
                rect: visionLightRect,
                isSelected: input.selectedNode == .visionLight,
                isActive: input.ssot.light != nil || input.fieldConnected
            ),
            ComposeCardFrame(
                id: .visionCamera,
                rect: visionCameraRect,
                isSelected: input.selectedNode == .visionCamera,
                isActive: input.ssot.camera != nil || input.fieldConnected
            ),
        ]

        for (part, rect) in stemRects {
            let stem = input.ssot.stems[part]
            let audible = (stem?.level ?? 0) > 0.01 && !(stem?.muted ?? false)
            cards.append(ComposeCardFrame(
                id: .soundStem(part),
                rect: rect,
                isSelected: input.selectedNode == .soundStem(part),
                isActive: audible
            ))
        }

        cards.append(ComposeCardFrame(
            id: .fieldSSOT,
            rect: fieldRect,
            isSelected: input.selectedNode == .fieldSSOT,
            isActive: input.fieldConnected
        ))

        // ケーブル一覧の組み立て
        let lightActive = !input.blackout
        var cables: [ComposeCableFrame] = [
            ComposeCableFrame(
                id: duct0Reqs[0].id,
                from: .ceilingGrid,
                to: .visionLight,
                points: FlowCableRouter.routePoints(
                    from: CGPoint(x: ceilingRect.maxX, y: duct0Reqs[0].entryY),
                    to: CGPoint(x: visionLightRect.minX, y: duct0Reqs[0].exitY),
                    ductMinX: duct0MinX,
                    lane: duct0Lanes[duct0Reqs[0].id]
                ),
                semantic: .visionLight,
                energized: lightActive
            ),
            ComposeCableFrame(
                id: duct0Reqs[1].id,
                from: .floorAndFog,
                to: .visionLight,
                points: FlowCableRouter.routePoints(
                    from: CGPoint(x: floorRect.maxX, y: duct0Reqs[1].entryY),
                    to: CGPoint(x: visionLightRect.minX, y: duct0Reqs[1].exitY),
                    ductMinX: duct0MinX,
                    lane: duct0Lanes[duct0Reqs[1].id]
                ),
                semantic: .visionLight,
                energized: lightActive
            ),
            ComposeCableFrame(
                id: duct0Reqs[2].id,
                from: .pattern,
                to: .visionLight,
                points: FlowCableRouter.routePoints(
                    from: CGPoint(x: patternRect.maxX, y: duct0Reqs[2].entryY),
                    to: CGPoint(x: visionLightRect.minX, y: duct0Reqs[2].exitY),
                    ductMinX: duct0MinX,
                    lane: duct0Lanes[duct0Reqs[2].id]
                ),
                semantic: .visionLight,
                energized: true
            ),
            ComposeCableFrame(
                id: duct0Reqs[3].id,
                from: .cameraRig,
                to: .visionCamera,
                points: FlowCableRouter.routePoints(
                    from: CGPoint(x: cameraRect.maxX, y: duct0Reqs[3].entryY),
                    to: CGPoint(x: visionCameraRect.minX, y: duct0Reqs[3].exitY),
                    ductMinX: duct0MinX,
                    lane: duct0Lanes[duct0Reqs[3].id]
                ),
                semantic: .visionCamera,
                energized: true
            ),
            ComposeCableFrame(
                id: duct1Reqs[0].id,
                from: .visionLight,
                to: .fieldSSOT,
                points: FlowCableRouter.routePoints(
                    from: CGPoint(x: visionLightRect.maxX, y: duct1Reqs[0].entryY),
                    to: CGPoint(x: fieldRect.minX, y: duct1Reqs[0].exitY),
                    ductMinX: duct1MinX,
                    lane: duct1Lanes[duct1Reqs[0].id]
                ),
                semantic: .visionLight,
                energized: input.fieldConnected && lightActive
            ),
            ComposeCableFrame(
                id: duct1Reqs[1].id,
                from: .visionCamera,
                to: .fieldSSOT,
                points: FlowCableRouter.routePoints(
                    from: CGPoint(x: visionCameraRect.maxX, y: duct1Reqs[1].entryY),
                    to: CGPoint(x: fieldRect.minX, y: duct1Reqs[1].exitY),
                    ductMinX: duct1MinX,
                    lane: duct1Lanes[duct1Reqs[1].id]
                ),
                semantic: .visionCamera,
                energized: input.fieldConnected
            ),
        ]

        for (idx, (part, rect)) in stemRects.enumerated() {
            let req = duct1Reqs[idx + 2]
            let stem = input.ssot.stems[part]
            let energized = input.fieldConnected && (stem?.level ?? 0) > 0.01 && !(stem?.muted ?? false)
            cables.append(ComposeCableFrame(
                id: req.id,
                from: .soundStem(part),
                to: .fieldSSOT,
                points: FlowCableRouter.routePoints(
                    from: CGPoint(x: rect.maxX, y: req.entryY),
                    to: CGPoint(x: fieldRect.minX, y: req.exitY),
                    ductMinX: duct1MinX,
                    lane: duct1Lanes[req.id]
                ),
                semantic: .soundStem(part),
                energized: energized
            ))
        }

        let canvasWidth = snap8(fieldRect.maxX + marginX)
        let canvasHeight = snap8(max(contentHeight, fieldRect.maxY + marginY))
        return ComposeFlowLayout(
            canvasSize: CGSize(width: canvasWidth, height: canvasHeight),
            cards: cards,
            cables: cables
        )
    }
}
