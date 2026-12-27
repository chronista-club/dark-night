// Action: mem_1CiDbnCiW33pxJQW5eHnut
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-003)
// club-field (~hq / @owner~name) Principal アドレス・4段階スコープ・FieldSSOTSnapshot 投影・エコーループ抑止プランナ

import CreoUI
import Foundation
import SwiftUI
import UnisonClient

public enum BandPart: String, CaseIterable, Codable, Identifiable, Sendable {
    case guitar
    case bass
    case drums
    case kbd

    public var id: String { rawValue }
    public var slotName: String { "sound.\(rawValue)" }

    public var shortTitle: String {
        switch self {
        case .guitar: return "GT"
        case .bass: return "BA"
        case .drums: return "DR"
        case .kbd: return "KBD"
        }
    }

    public var displayTitle: String {
        switch self {
        case .guitar: return "Guitar"
        case .bass: return "Bass"
        case .drums: return "Drums"
        case .kbd: return "Kbd"
        }
    }

    public var creoIcon: CreoIconName {
        switch self {
        case .guitar: return .star
        case .bass: return .magnet
        case .drums: return .record
        case .kbd: return .pianoKeys
        }
    }

    public var accentColor: Color {
        switch self {
        case .guitar: return Color(red: 0.96, green: 0.56, blue: 0.24)
        case .bass: return Color(red: 0.36, green: 0.68, blue: 0.98)
        case .drums: return Color(red: 0.95, green: 0.38, blue: 0.44)
        case .kbd: return Color(red: 0.38, green: 0.86, blue: 0.66)
        }
    }
}

public enum ClubFieldScope: String, CaseIterable, Codable, Sendable {
    case loopback
    case lan
    case hubShared = "hub_shared"
    case hubPublic = "hub_public"

    public var isHubPublishable: Bool {
        switch self {
        case .loopback, .lan: return false
        case .hubShared, .hubPublic: return true
        }
    }

    public func badgeTitle(in language: AppLanguage) -> String {
        switch self {
        case .loopback: return "Loopback"
        case .lan: return "LAN"
        case .hubShared: return language.text("Hub Shared", "Hub 共有", "Hub geteilt")
        case .hubPublic: return language.text("Hub Public", "Hub 公開", "Hub öffentlich")
        }
    }
}

public enum ClubFieldTargetError: String, Equatable, Error, Sendable {
    case empty
    case whitespace
    case roomHash
    case missingTilde
    case multipleTilde
    case emptyName
    case atInName
    case ownerMissingAt
    case emptyOwner
    case invalidOwner

    public func localizedGuidance(in language: AppLanguage) -> String {
        switch self {
        case .roomHash:
            return language.text(
                "'#' is a Room symbol; use '~<name>' or '@<owner>~<name>' for a Field",
                "`#` は Room の記号です。Field は `~<name>` か `@<owner>~<name>` の形で指定してください",
                "'#' ist ein Room-Symbol; verwende '~<name>' oder '@<owner>~<name>' für ein Field"
            )
        default:
            return language.text(
                "Invalid Field address (expected '~<name>' or '@<owner>~<name>')",
                "Field アドレスが不正です（`~<name>` または `@<owner>~<name>`）",
                "Ungültige Field-Adresse ('~<name>' oder '@<owner>~<name>' erwartet)"
            )
        }
    }
}

public struct ClubFieldTarget: Equatable, Sendable {
    public static let defaultHq = ClubFieldTarget(owner: "", name: "hq")

    public let owner: String
    public let name: String

    public init(owner: String, name: String) {
        self.owner = owner
        self.name = name
    }

    public static func parse(_ raw: String) -> Result<ClubFieldTarget, ClubFieldTargetError> {
        guard !raw.isEmpty else { return .failure(.empty) }
        guard !raw.unicodeScalars.contains(where: \.properties.isWhitespace) else {
            return .failure(.whitespace)
        }
        guard !raw.contains("#") else { return .failure(.roomHash) }

        let normalized = raw
            .replacingOccurrences(of: "\u{301C}", with: "~")
            .replacingOccurrences(of: "\u{FF5E}", with: "~")

        let parts = normalized.split(separator: "~", omittingEmptySubsequences: false)
        if parts.count < 2 { return .failure(.missingTilde) }
        if parts.count > 2 { return .failure(.multipleTilde) }

        let ownerPart = parts[0]
        let namePart = parts[1]
        guard !namePart.isEmpty else { return .failure(.emptyName) }
        guard !namePart.contains("@") else { return .failure(.atInName) }

        let resolvedOwner: String
        if ownerPart.isEmpty {
            resolvedOwner = ""
        } else if ownerPart.hasPrefix("@") {
            let handle = ownerPart.dropFirst()
            guard !handle.isEmpty else { return .failure(.emptyOwner) }
            guard !handle.contains("@") else { return .failure(.invalidOwner) }
            resolvedOwner = String(handle)
        } else {
            return .failure(.ownerMissingAt)
        }
        return .success(ClubFieldTarget(owner: resolvedOwner, name: String(namePart)))
    }

    public static func parseError(_ raw: String) -> ClubFieldTargetError? {
        switch parse(raw) {
        case .success: return nil
        case .failure(let err): return err
        }
    }

    public init?(_ raw: String) {
        guard case .success(let target) = Self.parse(raw) else { return nil }
        self = target
    }

    public var canonical: String {
        owner.isEmpty ? "~\(name)" : "@\(owner)~\(name)"
    }

    public var scope: ClubFieldScope {
        if owner.isEmpty { return .loopback }
        if owner == "world" { return .hubPublic }
        if owner.lowercased().hasSuffix(".local") || !Self.matchesHubHandle(owner) { return .lan }
        return .hubShared
    }

    public var isHubPublishable: Bool { scope.isHubPublishable }

    private static func matchesHubHandle(_ owner: String) -> Bool {
        let bytes = Array(owner.utf8)
        guard (1...31).contains(bytes.count) else { return false }
        let isLowerOrDigit = { (b: UInt8) in (b >= 97 && b <= 122) || (b >= 48 && b <= 57) }
        guard isLowerOrDigit(bytes[0]) else { return false }
        return bytes.dropFirst().allSatisfy { isLowerOrDigit($0) || $0 == 45 }
    }
}

public struct ClubFieldAddress: Equatable, Sendable {
    public static let defaultValue = ClubFieldAddress(host: "::1", port: 7879)

    public let host: String
    public let port: UInt16

    public init(host: String, port: UInt16) {
        self.host = host
        self.port = port
    }

    public init?(_ raw: String) {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let colon = trimmed.lastIndex(of: ":"),
              let port = UInt16(trimmed[trimmed.index(after: colon)...]),
              port > 0
        else { return nil }

        let hostPart = trimmed[..<colon]
        if hostPart.hasPrefix("["), hostPart.hasSuffix("]"), hostPart.count > 2 {
            self.host = String(hostPart.dropFirst().dropLast())
        } else {
            guard !hostPart.isEmpty, !hostPart.contains(":"), !hostPart.contains(where: \.isWhitespace) else {
                return nil
            }
            self.host = String(hostPart)
        }
        self.port = port
    }

    public var canonical: String {
        host.contains(":") ? "[\(host)]:\(port)" : "\(host):\(port)"
    }

    public var unison: Endpoint { .host(host, port: port) }
}

public struct ClubFieldConfig: Equatable, Sendable, CustomDebugStringConvertible {
    public let enabled: Bool
    public let address: ClubFieldAddress
    /// CLI `--field`・環境変数 `DARK_NIGHT_FIELD_TARGET`・または UI 手動切替で明示されたターゲット。
    /// `nil` のときは接続のたび `presence.List` から手元 Field（`~hq` 等）を自動選択し、`List` 未対応時のみ `~hq` にフォールバックする。
    public let pinnedTarget: ClubFieldTarget?
    /// 現在有効（または自動検出前の初期フォールバック）なターゲット。自動追従で `~hq` へ入場すると `~hq` に更新される。
    public var target: ClubFieldTarget
    /// Chronista Hub が署名した入場券（EdDSA JWT）。ログへの漏洩を防ぐため `debugDescription` ではマスクする。
    public let joinToken: String?

    public var isAutoDiscover: Bool { pinnedTarget == nil }

    public var debugDescription: String {
        let tokenMask = joinToken == nil ? "nil" : "\"…\""
        return "ClubFieldConfig(enabled: \(enabled), address: \(address.canonical), pinnedTarget: \(pinnedTarget?.canonical ?? "nil"), target: \(target.canonical), joinToken: \(tokenMask))"
    }

    public init(
        enabled: Bool,
        address: ClubFieldAddress,
        target: ClubFieldTarget,
        joinToken: String? = nil
    ) {
        self.enabled = enabled
        self.address = address
        self.pinnedTarget = target
        self.target = target
        self.joinToken = Self.normalizeToken(joinToken)
    }

    public init(
        enabled: Bool,
        address: ClubFieldAddress,
        pinnedTarget: ClubFieldTarget?,
        fallbackTarget: ClubFieldTarget = .defaultHq,
        joinToken: String? = nil
    ) {
        self.enabled = enabled
        self.address = address
        self.pinnedTarget = pinnedTarget
        self.target = pinnedTarget ?? fallbackTarget
        self.joinToken = Self.normalizeToken(joinToken)
    }

    private static func normalizeToken(_ raw: String?) -> String? {
        guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
            return nil
        }
        return trimmed
    }

    public static func resolve(
        arguments: [String] = CommandLine.arguments,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> ClubFieldConfig {
        var cliNoField = false
        var cliAddr: ClubFieldAddress?
        var cliTarget: ClubFieldTarget?
        var cliToken: String?

        var idx = 1
        while idx < arguments.count {
            let arg = arguments[idx]
            if arg == "--no-field" {
                cliNoField = true
            } else if arg == "--field-addr", idx + 1 < arguments.count {
                cliAddr = ClubFieldAddress(arguments[idx + 1])
                idx += 1
            } else if arg == "--field", idx + 1 < arguments.count {
                cliTarget = ClubFieldTarget(arguments[idx + 1])
                idx += 1
            } else if arg == "--field-token", idx + 1 < arguments.count {
                cliToken = arguments[idx + 1]
                idx += 1
            }
            idx += 1
        }

        let envDisabled = ["0", "false", "off", "no"].contains(
            environment["DARK_NIGHT_FIELD"]?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() ?? ""
        )
        let enabled = !cliNoField && !envDisabled

        let address = cliAddr
            ?? environment["DARK_NIGHT_FIELD_ADDR"].flatMap(ClubFieldAddress.init)
            ?? .defaultValue
        let explicitTarget = cliTarget
            ?? environment["DARK_NIGHT_FIELD_TARGET"]
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .flatMap(ClubFieldTarget.init)
        let token = normalizeToken(cliToken)
            ?? normalizeToken(environment["DARK_NIGHT_FIELD_TOKEN"])
            ?? normalizeToken(environment["CLUB_FIELD_JOIN_TOKEN"])

        return ClubFieldConfig(
            enabled: enabled,
            address: address,
            pinnedTarget: explicitTarget,
            fallbackTarget: .defaultHq,
            joinToken: token
        )
    }
}

public struct ClubFieldInfo: Codable, Equatable, Sendable {
    public var owner: String
    public var name: String
    public var place: String
    public var life: UInt64
}

public enum ClubFieldProtocol {
    public static let presenceChannel = "presence"
    public static let feedChannel = "feed"
    public static let listMethod = "List"

    public struct ListedFieldEntry: Codable, Equatable, Sendable {
        public var owner: String
        public var name: String

        public init(owner: String, name: String) {
            self.owner = owner
            self.name = name
        }

        public var asTarget: ClubFieldTarget? {
            let canonical = owner.isEmpty ? "~\(name)" : "@\(owner)~\(name)"
            return ClubFieldTarget(canonical)
        }
    }

    private struct ListReply: Decodable {
        let fields: [ListedFieldEntry]
    }

    private struct JoinPayload: Encodable {
        let owner: String
        let name: String
        let join_token: String?
    }

    private struct RefusalProbe: Decodable {
        let error: String?
    }

    /// `presence.List` 結果から手元 Field（`owner == ""`、例 `~hq`）を最優先で選び、無ければ最初の有効な `fields[0]` を返す。
    public static func selectPreferredListedField(_ entries: [ListedFieldEntry]) -> ClubFieldTarget? {
        let valid = entries.compactMap(\.asTarget)
        return valid.first(where: { $0.owner.isEmpty }) ?? valid.first
    }

    public static func parseAndSelectListedField(_ data: Data) -> ClubFieldTarget? {
        guard let reply = try? JSONDecoder().decode(ListReply.self, from: data) else {
            return nil
        }
        return selectPreferredListedField(reply.fields)
    }

    public static func discoverTarget(
        on presence: RawStreamChannel,
        timeout: Duration = .seconds(2)
    ) async -> ClubFieldTarget? {
        guard let replyData = try? await presence.requestRaw(
            method: listMethod,
            payload: Data("{}".utf8),
            timeout: timeout
        ) else {
            return nil
        }
        return parseAndSelectListedField(replyData)
    }

    public static func join(
        connection: Connection,
        target: ClubFieldTarget,
        joinToken: String? = nil,
        feedPatience: Duration = UnisonSync.feedPatience
    ) async throws -> (info: ClubFieldInfo, slave: ConnectedSlave) {
        let (_, info, slave) = try await join(
            connection: connection,
            pinnedTarget: target,
            joinToken: joinToken,
            feedPatience: feedPatience
        )
        return (info, slave)
    }

    public static func join(
        connection: Connection,
        pinnedTarget: ClubFieldTarget?,
        joinToken: String? = nil,
        feedPatience: Duration = UnisonSync.feedPatience
    ) async throws -> (target: ClubFieldTarget, info: ClubFieldInfo, slave: ConnectedSlave) {
        let acceptor = await FeedAcceptor.register(on: connection, channel: feedChannel)
        let presence = try await connection.openRawChannel(presenceChannel)
        do {
            let resolvedTarget: ClubFieldTarget
            if let pinnedTarget {
                resolvedTarget = pinnedTarget
            } else if let discovered = await discoverTarget(on: presence) {
                resolvedTarget = discovered
            } else {
                resolvedTarget = .defaultHq
            }

            let requestData = try JSONEncoder().encode(
                JoinPayload(owner: resolvedTarget.owner, name: resolvedTarget.name, join_token: joinToken)
            )
            let replyData = try await presence.requestRaw(
                method: UnisonSync.joinMethod,
                payload: requestData
            )
            if let refusal = try? JSONDecoder().decode(RefusalProbe.self, from: replyData),
               let reason = refusal.error, !reason.isEmpty
            {
                throw SyncError.refused(reason)
            }
            let info = try JSONDecoder().decode(ClubFieldInfo.self, from: replyData)
            let joinedCanonical = info.owner.isEmpty ? "~\(info.name)" : "@\(info.owner)~\(info.name)"
            let joinedTarget = ClubFieldTarget(joinedCanonical) ?? resolvedTarget
            let snapshot = try Snapshot(jsonData: replyData)
            let feed = try await acceptor.wait(timeout: feedPatience)
            let connected = ConnectedSlave.attach(
                snapshot: snapshot,
                controlChannel: presence,
                feedStream: feed
            )
            return (joinedTarget, info, connected)
        } catch {
            await presence.close()
            throw error
        }
    }
}

// MARK: - Field SSOT Payloads & Pure Projection

public struct SoundStemPayload: Codable, Equatable, Sendable {
    public var active: String?
    public var level: Double
    public var peak: Double
    public var muted: Bool
    public var voices: Int
    public var rev: UInt64?

    public static let silent = SoundStemPayload(active: nil, level: 0, peak: 0, muted: false, voices: 0, rev: nil)

    public init(active: String?, level: Double, peak: Double, muted: Bool, voices: Int, rev: UInt64? = nil) {
        self.active = active
        self.level = level
        self.peak = peak
        self.muted = muted
        self.voices = voices
        self.rev = rev
    }
}

public struct FieldPulsePayload: Codable, Equatable, Sendable {
    public var bpm: Double?
    public var playing: Bool
    public var storyBeat: Double?

    enum CodingKeys: String, CodingKey {
        case bpm
        case playing
        case storyBeat = "story_beat"
    }

    public init(bpm: Double?, playing: Bool, storyBeat: Double?) {
        self.bpm = bpm
        self.playing = playing
        self.storyBeat = storyBeat
    }
}

public struct FieldVisionCamera: Equatable, Sendable {
    public var rig: String
    public var rev: UInt64?

    public init(rig: String, rev: UInt64? = nil) {
        self.rig = rig
        self.rev = rev
    }
}

public struct FieldVisionLight: Equatable, Sendable {
    public var ceiling: Double?
    public var floor: Double?
    public var density: Double?
    public var accentMix: Double?
    public var blackout: Bool
    public var released: Bool
    public var rev: UInt64?

    public init(
        ceiling: Double?,
        floor: Double?,
        density: Double? = nil,
        accentMix: Double? = nil,
        blackout: Bool,
        released: Bool,
        rev: UInt64? = nil
    ) {
        self.ceiling = ceiling
        self.floor = floor
        self.density = density
        self.accentMix = accentMix
        self.blackout = blackout
        self.released = released
        self.rev = rev
    }
}

public struct FieldCueEvent: Codable, Equatable, Sendable {
    public static let darkNightLabel = "dark-night"

    public var seq: UInt64
    public var kind: String
    public var label: String?
    public var rev: UInt64?

    enum CodingKeys: String, CodingKey {
        case seq, kind, label
    }

    public init(seq: UInt64, kind: String, label: String?, rev: UInt64? = nil) {
        self.seq = seq
        self.kind = kind
        self.label = label
        self.rev = rev
    }
}

public struct FieldSSOTSnapshot: Equatable, Sendable {
    public static let visionCameraSlot = "vision.camera"
    public static let visionLightSlot = "vision.light"
    public static let pulseSlot = ".pulse"
    public static let cueSlot = ".cue"

    public var stems: [BandPart: SoundStemPayload]
    public var pulse: FieldPulsePayload?
    public var camera: FieldVisionCamera?
    public var light: FieldVisionLight?
    public var cue: FieldCueEvent?
    public var hasLiveCue: Bool

    public static let empty = FieldSSOTSnapshot(
        stems: [:],
        pulse: nil,
        camera: nil,
        light: nil,
        cue: nil,
        hasLiveCue: false
    )

    public init(
        stems: [BandPart: SoundStemPayload],
        pulse: FieldPulsePayload?,
        camera: FieldVisionCamera?,
        light: FieldVisionLight?,
        cue: FieldCueEvent?,
        hasLiveCue: Bool = false
    ) {
        self.stems = stems
        self.pulse = pulse
        self.camera = camera
        self.light = light
        self.cue = cue
        self.hasLiveCue = hasLiveCue
    }

    /// 入場前の古い snapshot `.cue` のみでは `true` にせず、ライブ受信した `.cue` または `sound.*` / `.pulse` があるときのみ `true` とする。
    public var hasMusicalSignal: Bool {
        !stems.isEmpty || pulse != nil || hasLiveCue
    }

    /// `night-core::SoundStemsSnapshot::synthesize_energy` と同一の合成式 (`0.65 * active_rms + 0.35 * band_rms`)。
    public var synthesizedEnergyRMS: Double {
        guard !stems.isEmpty else { return 0.0 }
        var sumSqAll = 0.0
        var activeCount = 0
        var sumSqActive = 0.0
        for part in BandPart.allCases {
            guard let stem = stems[part] else { continue }
            let lv = stem.muted ? 0.0 : min(max(stem.level, 0.0), 1.0)
            sumSqAll += lv * lv
            if lv > 1e-4 {
                activeCount += 1
                sumSqActive += lv * lv
            }
        }
        guard activeCount > 0 else { return 0.0 }
        let activeRMS = (sumSqActive / Double(activeCount)).squareRoot()
        let bandRMS = (sumSqAll / 4.0).squareRoot()
        return min(max(0.65 * activeRMS + 0.35 * bandRMS, 0.0), 1.0)
    }

    public var synthesizedEnergyPeak: Double {
        var maxPeak = 0.0
        for stem in stems.values where !stem.muted {
            maxPeak = max(maxPeak, stem.peak, stem.level)
        }
        return min(max(max(maxPeak, synthesizedEnergyRMS), 0.0), 1.0)
    }

    public static func extract(from slots: [String: SlotState], hasLiveCue: Bool = false) -> FieldSSOTSnapshot {
        var stems: [BandPart: SoundStemPayload] = [:]
        for part in BandPart.allCases {
            if let slot = slots[part.slotName], let obj = jsonObject(slot.payload) {
                let level = clamp01(doubleValue(obj["level"]) ?? 0.0)
                let peak = clamp01(doubleValue(obj["peak"]) ?? level)
                let muted = (obj["muted"] as? Bool) ?? false
                let voices = max(0, Int((doubleValue(obj["voices"]) ?? 0.0).rounded(.towardZero)))
                let active = (obj["active"] as? String).flatMap { $0.isEmpty ? nil : $0 }
                stems[part] = SoundStemPayload(
                    active: active,
                    level: level,
                    peak: peak,
                    muted: muted,
                    voices: voices,
                    rev: slot.rev
                )
            }
        }

        var pulse: FieldPulsePayload?
        if let slot = slots[pulseSlot], let obj = jsonObject(slot.payload) {
            let rawBpm = doubleValue(obj["bpm"])
            let validBpm = rawBpm.flatMap { (1.0...1000.0).contains($0) ? $0 : nil }
            let playing = (obj["playing"] as? Bool) ?? false
            let beat = doubleValue(obj["story_beat"])
            pulse = FieldPulsePayload(bpm: validBpm, playing: playing, storyBeat: beat)
        }

        var camera: FieldVisionCamera?
        if let slot = slots[visionCameraSlot] {
            if let obj = jsonObject(slot.payload), let rig = obj["rig"] as? String, !rig.isEmpty {
                camera = FieldVisionCamera(rig: rig, rev: slot.rev)
            } else if let str = try? JSONDecoder().decode(String.self, from: slot.payload), !str.isEmpty {
                camera = FieldVisionCamera(rig: str, rev: slot.rev)
            }
        }

        var light: FieldVisionLight?
        if let slot = slots[visionLightSlot], let obj = jsonObject(slot.payload) {
            light = FieldVisionLight(
                ceiling: doubleValue(obj["ceiling"]),
                floor: doubleValue(obj["floor"]),
                density: doubleValue(obj["density"]),
                accentMix: doubleValue(obj["accent_mix"]),
                blackout: (obj["blackout"] as? Bool) ?? false,
                released: (obj["released"] as? Bool) ?? false,
                rev: slot.rev
            )
        }

        var cue: FieldCueEvent?
        if let slot = slots[cueSlot], let obj = jsonObject(slot.payload), let seq = uint64Value(obj["seq"]) {
            let kind = (obj["kind"] as? String) ?? ""
            if !kind.isEmpty {
                cue = FieldCueEvent(seq: seq, kind: kind, label: obj["label"] as? String, rev: slot.rev)
            }
        }

        return FieldSSOTSnapshot(
            stems: stems,
            pulse: pulse,
            camera: camera,
            light: light,
            cue: cue,
            hasLiveCue: hasLiveCue
        )
    }

    private static func jsonObject(_ data: Data) -> [String: Any]? {
        (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    private static func doubleValue(_ value: Any?) -> Double? {
        guard let num = value as? NSNumber, CFGetTypeID(num) != CFBooleanGetTypeID() else { return nil }
        let d = num.doubleValue
        return d.isFinite ? d : nil
    }

    private static func uint64Value(_ value: Any?) -> UInt64? {
        guard let d = doubleValue(value), d >= 0, d < 18_446_744_073_709_551_616 else { return nil }
        return UInt64(d.rounded(.towardZero))
    }

    private static func clamp01(_ v: Double) -> Double {
        v.isFinite ? min(max(v, 0.0), 1.0) : 0.0
    }
}

// MARK: - Outbound Vision & Loop-Free Sync Tracker

public struct VisionOutboundState: Equatable, Sendable {
    public var cameraRig: String
    public var ceiling: Double
    public var floor: Double
    public var density: Double
    public var accentMix: Double
    public var blackout: Bool
    public var released: Bool

    public init(
        cameraRig: String,
        ceiling: Double,
        floor: Double,
        density: Double,
        accentMix: Double,
        blackout: Bool,
        released: Bool
    ) {
        self.cameraRig = cameraRig
        self.ceiling = ceiling
        self.floor = floor
        self.density = density
        self.accentMix = accentMix
        self.blackout = blackout
        self.released = released
    }
}

public struct OutboundSlotPayload: Equatable, Sendable {
    public let slot: String
    public let json: Data
    public let immediate: Bool
}

public struct PlannedCuePayload: Equatable, Sendable {
    public let slot: String
    public let seq: UInt64
    public let json: Data
}

private struct QuantizedVisionLightKey: Equatable, Sendable {
    let ceilingMilli: Int
    let floorMilli: Int
    let densityMilli: Int
    let accentMilli: Int
    let blackout: Bool
    let released: Bool

    init(_ s: VisionOutboundState) {
        self.ceilingMilli = Int((s.ceiling * 1000.0).rounded())
        self.floorMilli = Int((s.floor * 1000.0).rounded())
        self.densityMilli = Int((s.density * 1000.0).rounded())
        self.accentMilli = Int((s.accentMix * 1000.0).rounded())
        self.blackout = s.blackout
        self.released = s.released
    }
}

public struct IncomingVisionKey: Equatable, Sendable {
    public let slot: String
    public let rev: UInt64

    public init(slot: String, rev: UInt64) {
        self.slot = slot
        self.rev = rev
    }
}

public enum IncomingVisionDecision: Equatable, Sendable {
    case accept
    case reject
    case deferred
}

public struct DarkNightFieldSyncTracker: Sendable {
    private var lastCameraRig: String?
    private var lastLightKey: QuantizedVisionLightKey?
    private var lastSeenVisionRev: [String: UInt64] = [:]
    private var ownVisionRevs: [String: Set<UInt64>] = [:]
    private var inFlightVisionSets: Int = 0
    private var deferredVisionUpdates: [IncomingVisionKey] = []
    private var cueSeqFloor: UInt64 = 0

    public init() {}

    public var hasInFlightVisionSets: Bool {
        inFlightVisionSets > 0
    }

    public mutating func resetForNewSession(initialCueSeq: UInt64 = 0) {
        lastCameraRig = nil
        lastLightKey = nil
        lastSeenVisionRev = [:]
        ownVisionRevs = [:]
        inFlightVisionSets = 0
        deferredVisionUpdates = []
        cueSeqFloor = max(cueSeqFloor, initialCueSeq)
    }

    public mutating func observeCueSeq(_ seq: UInt64?) {
        if let seq {
            cueSeqFloor = max(cueSeqFloor, seq)
        }
    }

    public mutating func recordSnapshotVisionRev(slot: String, rev: UInt64) {
        lastSeenVisionRev[slot] = rev
    }

    public mutating func recordOwnVisionRev(slot: String, rev: UInt64) {
        ownVisionRevs[slot, default: []].insert(rev)
    }

    /// `UnisonClient.Slave.setBytes` が return 前に `wakeChangeWaiters()` を呼ぶレースを防ぐため、
    /// 送出開始時に呼び出して `inFlightVisionSets` を立てる。
    public mutating func beginOutboundVisionSet() {
        inFlightVisionSets += 1
    }

    /// `inFlightVisionSets > 0` の間に到着した `vision.*` 更新は一旦キューに保留し、
    /// `completeOutboundVisionSet` で確定 `rev` が記録された直後に一括判定する。
    public mutating func evaluateOrDeferIncomingVision(slot: String, rev: UInt64) -> IncomingVisionDecision {
        if inFlightVisionSets > 0 {
            deferredVisionUpdates.append(IncomingVisionKey(slot: slot, rev: rev))
            return .deferred
        }
        return shouldAcceptIncomingVision(slot: slot, rev: rev) ? .accept : .reject
    }

    /// 送出完了（または失敗）時に呼び出し、`inFlightVisionSets == 0` に戻った時点で保留中の更新を判定して
    /// 外部ピア由来の確定更新だけを順序通り返す。
    public mutating func completeOutboundVisionSet(
        confirmedSlot: String?,
        confirmedRev: UInt64?
    ) -> [IncomingVisionKey] {
        if let slot = confirmedSlot, let rev = confirmedRev {
            recordOwnVisionRev(slot: slot, rev: rev)
        }
        inFlightVisionSets = max(0, inFlightVisionSets - 1)
        guard inFlightVisionSets == 0, !deferredVisionUpdates.isEmpty else {
            return []
        }
        let queued = deferredVisionUpdates
        deferredVisionUpdates.removeAll()
        var accepted: [IncomingVisionKey] = []
        for item in queued where shouldAcceptIncomingVision(slot: item.slot, rev: item.rev) {
            accepted.append(item)
        }
        return accepted
    }

    /// 自身が `setBytes` で確定させた `rev` であれば自己エコーとして破棄し `false` を返す。
    public mutating func shouldAcceptIncomingVision(slot: String, rev: UInt64) -> Bool {
        if let seen = lastSeenVisionRev[slot], rev <= seen {
            return false
        }
        lastSeenVisionRev[slot] = rev

        var set = ownVisionRevs[slot] ?? []
        let isOwn = set.remove(rev) != nil
        set = set.filter { $0 > rev }
        ownVisionRevs[slot] = set
        return !isOwn
    }

    /// 外部から引き継いだ `vision.camera` のみを吸収し、他方 (`vision.light`) の未送出 override を潰さない。
    public mutating func absorbExternalCamera(rig: String, rev: UInt64? = nil) {
        lastCameraRig = rig
        if let rev {
            lastSeenVisionRev[FieldSSOTSnapshot.visionCameraSlot] = rev
        }
    }

    /// 外部から引き継いだ `vision.light` のみを吸収し、他方 (`vision.camera`) の未送出 override を潰さない。
    public mutating func absorbExternalLight(appliedState: VisionOutboundState, rev: UInt64? = nil) {
        lastLightKey = QuantizedVisionLightKey(appliedState)
        if let rev {
            lastSeenVisionRev[FieldSSOTSnapshot.visionLightSlot] = rev
        }
    }

    private func isDiscreteLightJump(for key: QuantizedVisionLightKey) -> Bool {
        let prev = lastLightKey
        return prev == nil
            || prev?.blackout != key.blackout
            || (!(prev?.released ?? false) && key.released)
    }

    private static func encodeVisionLightPayload(_ current: VisionOutboundState, immediate: Bool) -> OutboundSlotPayload? {
        let round3 = { (v: Double) in (v * 1000.0).rounded() / 1000.0 }
        let obj: [String: Any] = [
            "ceiling": round3(current.ceiling),
            "floor": round3(current.floor),
            "density": round3(current.density),
            "accent_mix": round3(current.accentMix),
            "blackout": current.blackout,
            "released": current.released,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]) else {
            return nil
        }
        return OutboundSlotPayload(
            slot: FieldSSOTSnapshot.visionLightSlot,
            json: data,
            immediate: immediate
        )
    }

    /// 状態を一切進めずに、連続ノブ変化による未コミットの `vision.light` 差分があるかだけを判定する。
    public func hasUncommittedContinuousLightDiff(current: VisionOutboundState) -> Bool {
        let key = QuantizedVisionLightKey(current)
        guard lastLightKey != key else { return false }
        return !isDiscreteLightJump(for: key)
    }

    /// カメラ切替・初回ライト・Blackout 遷移・Release 遷移など、即時送出すべき項目だけをコミットして返す。
    public mutating func planImmediateVisionDiff(current: VisionOutboundState) -> [OutboundSlotPayload] {
        var items: [OutboundSlotPayload] = []

        if lastCameraRig != current.cameraRig {
            lastCameraRig = current.cameraRig
            let obj: [String: Any] = ["rig": current.cameraRig]
            if let data = try? JSONSerialization.data(withJSONObject: obj, options: [.sortedKeys]) {
                items.append(OutboundSlotPayload(
                    slot: FieldSSOTSnapshot.visionCameraSlot,
                    json: data,
                    immediate: true
                ))
            }
        }

        let key = QuantizedVisionLightKey(current)
        if lastLightKey != key && isDiscreteLightJump(for: key) {
            lastLightKey = key
            if let payload = Self.encodeVisionLightPayload(current, immediate: true) {
                items.append(payload)
            }
        }

        return items
    }

    /// 33ms コアレスタイマー満了時に、最新の連続 `vision.light` 差分をコミットして返す。
    public mutating func planContinuousLightDiff(current: VisionOutboundState) -> OutboundSlotPayload? {
        let key = QuantizedVisionLightKey(current)
        guard lastLightKey != key else { return nil }
        let discrete = isDiscreteLightJump(for: key)
        lastLightKey = key
        return Self.encodeVisionLightPayload(current, immediate: discrete)
    }

    public mutating func planVisionDiff(current: VisionOutboundState) -> [OutboundSlotPayload] {
        var items = planImmediateVisionDiff(current: current)
        if let cont = planContinuousLightDiff(current: current) {
            items.append(cont)
        }
        return items
    }

    public mutating func planCue(kind: String, remoteSeq: UInt64? = nil) -> PlannedCuePayload {
        let base = max(remoteSeq ?? 0, cueSeqFloor)
        let nextSeq = base == .max ? base : base + 1
        cueSeqFloor = nextSeq
        let event = FieldCueEvent(seq: nextSeq, kind: kind, label: FieldCueEvent.darkNightLabel)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let data = (try? encoder.encode(event)) ?? Data("{}".utf8)
        return PlannedCuePayload(slot: FieldSSOTSnapshot.cueSlot, seq: nextSeq, json: data)
    }
}
