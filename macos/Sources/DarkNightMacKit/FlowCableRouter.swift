// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-002)
// データセンター職人の直交ハーネス配線 (6pt レーンピッチ・半径 6pt 円弧ベンド・斜め線ゼロ)

import CoreGraphics
import Foundation

public struct ComposeCableID: Hashable, Equatable, Sendable {
    public let raw: String

    public init(_ raw: String) {
        self.raw = raw
    }
}

public enum ComposeCableDirection: Equatable, Sendable {
    case straight
    case down
    case up
}

public enum FlowCableRouter {
    public static let lanePitch: CGFloat = 6
    public static let bendRadius: CGFloat = 6
    public static let ductMargin: CGFloat = 16
    public static let minDuctWidth: CGFloat = 48

    public struct LaneRequest: Equatable, Sendable {
        public let id: ComposeCableID
        public let entryY: CGFloat
        public let exitY: CGFloat

        public init(id: ComposeCableID, entryY: CGFloat, exitY: CGFloat) {
            self.id = id
            self.entryY = entryY
            self.exitY = exitY
        }

        public var direction: ComposeCableDirection {
            if abs(exitY - entryY) < 1e-6 { return .straight }
            return exitY > entryY ? .down : .up
        }
        public var minY: CGFloat { min(entryY, exitY) }
        public var maxY: CGFloat { max(entryY, exitY) }
    }

    public static func assignLanes(_ requests: [LaneRequest]) -> (lanes: [ComposeCableID: Int], laneCount: Int) {
        let turning = requests.filter { $0.direction != .straight }
        let ordered = turning.sorted(by: laneOrder)
        var placed: [(request: LaneRequest, lane: Int)] = []
        var lanes: [ComposeCableID: Int] = [:]
        for request in ordered {
            var lane = 0
            for other in placed where overlaps(request, other.request) {
                lane = max(lane, other.lane + 1)
            }
            placed.append((request, lane))
            lanes[request.id] = lane
        }
        let count = (placed.map(\.lane).max() ?? -1) + 1
        return (lanes, count)
    }

    private static func laneOrder(_ a: LaneRequest, _ b: LaneRequest) -> Bool {
        let da = a.direction, db = b.direction
        if da != db { return da == .down }
        if a.entryY != b.entryY {
            return da == .down ? a.entryY > b.entryY : a.entryY < b.entryY
        }
        if a.exitY != b.exitY {
            return da == .down ? a.exitY < b.exitY : a.exitY > b.exitY
        }
        return a.id.raw < b.id.raw
    }

    private static func overlaps(_ a: LaneRequest, _ b: LaneRequest) -> Bool {
        min(a.maxY, b.maxY) - max(a.minY, b.minY) >= -1e-6
    }

    /// 8pt 格子に切り上げたダクト幅を返し、次列のカード X 座標も必ず 8pt 格子に乗せる。
    public static func ductWidth(laneCount: Int) -> CGFloat {
        let raw = laneCount > 0
            ? max(minDuctWidth, ductMargin * 2 + CGFloat(laneCount - 1) * lanePitch)
            : minDuctWidth
        return ceil(raw / 8.0) * 8.0
    }

    public static func laneX(ductMinX: CGFloat, lane: Int) -> CGFloat {
        ductMinX + ductMargin + CGFloat(lane) * lanePitch
    }

    public static func routePoints(
        from start: CGPoint,
        to end: CGPoint,
        ductMinX: CGFloat,
        lane: Int?
    ) -> [CGPoint] {
        if abs(start.y - end.y) < 1e-6 || lane == nil {
            if abs(start.y - end.y) < 1e-6 {
                return [start, end]
            }
        }
        let x = laneX(ductMinX: ductMinX, lane: lane ?? 0)
        return [
            start,
            CGPoint(x: x, y: start.y),
            CGPoint(x: x, y: end.y),
            end,
        ]
    }

    public static func cornerRadius(previous: CGFloat, next: CGFloat) -> CGFloat {
        max(0, min(bendRadius, previous / 2, next / 2))
    }

    public static func path(for points: [CGPoint]) -> CGPath {
        let path = CGMutablePath()
        guard let first = points.first else { return path }
        path.move(to: first)
        guard points.count > 2 else {
            if let last = points.last, points.count == 2 {
                path.addLine(to: last)
            }
            return path
        }
        for i in 1..<(points.count - 1) {
            let prev = points[i - 1], corner = points[i], next = points[i + 1]
            let r = cornerRadius(previous: hypot(corner.x - prev.x, corner.y - prev.y),
                                 next: hypot(next.x - corner.x, next.y - corner.y))
            if r > 0.01 {
                path.addArc(tangent1End: corner, tangent2End: next, radius: r)
            } else {
                path.addLine(to: corner)
            }
        }
        path.addLine(to: points[points.count - 1])
        return path
    }
}
