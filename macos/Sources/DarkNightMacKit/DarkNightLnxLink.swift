// Action: mem_1CiDbnCiW33pxJQW5eHnut
// lnx-server 専用 AKAI LPD8 mk2 クライアント (物理 CoreMIDI 直読みゼロ・礼儀正しい Quiesce 返却)

import Foundation
import LnxClient

@MainActor
public final class DarkNightLnxLink: ObservableObject {
    public static let clientID = "dark-night"
    public static let displayName = "DarkNight"
    public static let lpd8GearID = "lpd8"

    @Published public private(set) var serverConnected = false
    @Published public private(set) var lpd8Leased = false

    public var onKnobInput: ((Int, Double) -> Void)?
    public var onPadHit: ((Int) -> Void)?
    public var onLog: ((String) -> Void)?

    private var runner: Task<Void, Never>?
    private var activeLeaseToken: String?

    public init() {}

    public func start() {
        runner?.cancel()
        runner = Task { [weak self] in
            while let self, !Task.isCancelled {
                await self.runSession()
                self.serverConnected = false
                self.lpd8Leased = false
                self.activeLeaseToken = nil
                if Task.isCancelled { break }
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }

    public func stop() {
        runner?.cancel()
        runner = nil
        serverConnected = false
        lpd8Leased = false
        activeLeaseToken = nil
    }

    private func runSession() async {
        do {
            let (client, initial) = try await Client.connect(
                clientID: Self.clientID,
                displayName: Self.displayName,
                nativeMIDI: false
            )
            serverConnected = true
            await applySnapshot(initial, client: client)

            for await event in client.events {
                if Task.isCancelled { break }
                switch event {
                case .state(let snap):
                    await applySnapshot(snap, client: client)
                case .quiesce(let gearID, _, let leaseToken):
                    if gearID == Self.lpd8GearID {
                        activeLeaseToken = nil
                        lpd8Leased = false
                        _ = try? await client.quiesced(gearID: gearID, leaseToken: leaseToken)
                        onLog?("lnx: released lpd8 lease politely")
                    }
                case .input(let gearID, let leaseToken, _, _, let controlID, _, let value):
                    guard gearID == Self.lpd8GearID, leaseToken == activeLeaseToken else { continue }
                    handleControlInput(controlID: controlID, value: value)
                }
            }
            await client.close()
        } catch {
            // lnx-server 未起動時は静かに 5s 再試行
        }
    }

    private func applySnapshot(_ snapshot: Snapshot, client: Client) async {
        let mySession = snapshot.sessionID
        guard let gear = snapshot.gears.first(where: { $0.gearID == Self.lpd8GearID }) else {
            activeLeaseToken = nil
            lpd8Leased = false
            return
        }

        if gear.present, gear.phase == "active", let lease = gear.lease, lease.sessionID == mySession {
            if activeLeaseToken != lease.token {
                activeLeaseToken = lease.token
                lpd8Leased = true
                onLog?("lnx: AKAI LPD8 mk2 lease active")
            }
            return
        }

        activeLeaseToken = nil
        lpd8Leased = false

        // 物理接続中かつ未割当のときのみ、奪わず (takeover: false) 礼儀正しく要求する
        if gear.present, gear.assignment.clientID == nil {
            _ = try? await client.setEnabled(
                gearID: Self.lpd8GearID,
                enabled: true,
                expectedRevision: gear.assignment.revision,
                takeover: false
            )
        }
    }

    private func handleControlInput(controlID: String, value: Double) {
        let lower = controlID.lowercased()
        if let idx = Self.trailingIndex1Based(lower, prefixes: ["knob.", "knob_", "knob", "k"]) {
            if (1...8).contains(idx) {
                let norm = value > 1.001 ? min(max(value / 127.0, 0.0), 1.0) : min(max(value, 0.0), 1.0)
                onKnobInput?(idx, norm)
            }
        } else if let idx = Self.trailingIndex1Based(lower, prefixes: ["pad.", "pad_", "pad", "p"]) {
            if (1...8).contains(idx), value > 0.0 {
                onPadHit?(idx - 1)
            }
        }
    }

    private static func trailingIndex1Based(_ text: String, prefixes: [String]) -> Int? {
        for p in prefixes where text.hasPrefix(p) {
            let rest = text.dropFirst(p.count)
            if let n = Int(rest) {
                return n
            }
        }
        return nil
    }
}
