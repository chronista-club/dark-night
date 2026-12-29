// Action: mem_1CiDbnCiW33pxJQW5eHnut, mem_1CiFBbbFivLb24khkpd4qF
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-001..REQ-WIN-005)

import Combine
import CoreGraphics
import CreoUI
import Foundation
import LnxClient
import Testing
import UnisonClient
@testable import DarkNightMacKit

struct DarkNightMacTests {
    // MARK: - REQ-WIN-001: 静止起動 & 5 動詞ステージ状態機械

    @Test func reqWin001StaticStartupAndFiveVerbStageShellPostures() {
        var shell = StageShellState()
        #expect(shell.workspaceStage == .compose)
        #expect(!shell.isPerformanceLocked)
        #expect(!shell.currentPosture.leftPeekOpen)
        #expect(shell.currentPosture.rightPeekOpen)
        #expect(shell.currentPosture.rightTab == .inspector)
        #expect(shell.leftPathname == "/compose")
        #expect(shell.rightPathname == "/inspector")

        // 現ステージの再押下で L-Peek 開閉トグル
        shell.navigateLeftRail(route: "/compose")
        #expect(shell.currentPosture.leftPeekOpen)
        shell.navigateLeftRail(route: "/compose")
        #expect(!shell.currentPosture.leftPeekOpen)

        // 別ステージ (Play) へ切り替えると移動先 L-Peek が開き、Play 既定姿勢 (rightPeekOpen=false, locked=true) になる
        shell.navigateLeftRail(route: "/play")
        #expect(shell.workspaceStage == .play)
        #expect(shell.isPerformanceLocked)
        #expect(shell.currentPosture.leftPeekOpen)
        #expect(!shell.currentPosture.rightPeekOpen)
        #expect(shell.rightPathname.isEmpty)

        // 右 Rail 操作後に Compose へ戻ると Compose 側の姿勢が復元される
        shell.navigateRightRail(route: "/lpd8")
        #expect(shell.currentPosture.rightPeekOpen)
        #expect(shell.currentPosture.rightTab == .lpd8)

        shell.navigateLeftRail(route: "/compose")
        #expect(shell.workspaceStage == .compose)
        #expect(!shell.isPerformanceLocked)
        #expect(shell.currentPosture.rightPeekOpen)
        #expect(shell.currentPosture.rightTab == .inspector)
    }

    // MARK: - REQ-WIN-002: 構図 X 直交 Node Flow (8pt 格子 & 6pt 円弧ベンド・斜め線ゼロ)

    @Test func reqWin002PatternXComposeOrthogonalNodeFlowLayoutAndLanes() {
        let ssot = FieldSSOTSnapshot.empty
        let input = ComposeFlowInput(
            ceilingPct: 75,
            densityPct: 100,
            accentPct: 35,
            floorPct: 64,
            patternTitle: "01_bunker_breathe",
            cameraRig: "wide",
            blackout: false,
            released: true,
            fieldTarget: "~hq",
            fieldScope: .loopback,
            fieldConnected: true,
            ssot: ssot,
            selectedNode: .ceilingGrid
        )

        let layoutA = ComposeFlowLayoutMath.layout(input)
        let layoutB = ComposeFlowLayoutMath.layout(input)
        #expect(layoutA == layoutB)

        // 構図 X の全 11 カードが存在すること (列0: 4空間ソース, 列1: vision 2 + sound 4, 列2: FIELD 1)
        #expect(layoutA.cards.count == 11)
        #expect(layoutA.cards.contains { $0.id == .ceilingGrid })
        #expect(layoutA.cards.contains { $0.id == .floorAndFog })
        #expect(layoutA.cards.contains { $0.id == .pattern })
        #expect(layoutA.cards.contains { $0.id == .cameraRig })
        #expect(layoutA.cards.contains { $0.id == .visionLight })
        #expect(layoutA.cards.contains { $0.id == .visionCamera })
        for part in BandPart.allCases {
            #expect(layoutA.cards.contains { $0.id == .soundStem(part) })
        }
        #expect(layoutA.cards.contains { $0.id == .fieldSSOT })

        // 全カードが 8pt 格子に整列していること
        for card in layoutA.cards {
            #expect(card.rect.minX.truncatingRemainder(dividingBy: 8) == 0)
            #expect(card.rect.minY.truncatingRemainder(dividingBy: 8) == 0)
            #expect(card.rect.width.truncatingRemainder(dividingBy: 8) == 0)
            #expect(card.rect.height.truncatingRemainder(dividingBy: 8) == 0)
        }

        // 全ケーブルが純粋な水平・垂直線分のみで構成され、斜め線分が 1 本も存在しないこと
        #expect(layoutA.cables.count == 10) // 列0->列1: 4本, 列1->列2(FIELD): 6本
        for cable in layoutA.cables {
            #expect(cable.points.count >= 2)
            for idx in 0..<(cable.points.count - 1) {
                let a = cable.points[idx]
                let b = cable.points[idx + 1]
                let isHorizontal = abs(a.y - b.y) < 1e-6
                let isVertical = abs(a.x - b.x) < 1e-6
                #expect(isHorizontal || isVertical)
            }
            let cgPath = FlowCableRouter.path(for: cable.points)
            #expect(!cgPath.isEmpty)
        }
    }

    // MARK: - REQ-WIN-003: club-field Principal アドレス・SSOT 投影・エコーループ抑止

    @Test func reqWin003FieldTargetScopesProjectionAndLoopFreeSyncTracker() throws {
        let hq = try #require(ClubFieldTarget("~hq"))
        #expect(hq.owner.isEmpty)
        #expect(hq.name == "hq")
        #expect(hq.canonical == "~hq")
        #expect(hq.scope == .loopback)
        #expect(!hq.isHubPublishable)

        // 全角チルダ 〜 (U+301C) / ～ (U+FF5E) の正規化
        #expect(ClubFieldTarget("〜hq")?.canonical == "~hq")
        #expect(ClubFieldTarget("～hq")?.canonical == "~hq")
        #expect(ClubFieldTarget("@anycreative〜hq")?.canonical == "@anycreative~hq")
        #expect(ClubFieldTarget("@anycreative～hq")?.canonical == "@anycreative~hq")

        let lan = try #require(ClubFieldTarget("@mito-mba.local~studio"))
        #expect(lan.scope == .lan)
        #expect(!lan.isHubPublishable)

        let shared = try #require(ClubFieldTarget("@anycreative~hq"))
        #expect(shared.scope == .hubShared)
        #expect(shared.isHubPublishable)

        let world = try #require(ClubFieldTarget("@world~field"))
        #expect(world.scope == .hubPublic)
        #expect(world.isHubPublishable)

        #expect(ClubFieldTarget("") == nil)
        #expect(ClubFieldTarget("studio") == nil)
        #expect(ClubFieldTarget(" ~hq") == nil)
        #expect(ClubFieldTarget("~hq ") == nil)
        #expect(ClubFieldTarget("#hq") == nil)
        #expect(ClubFieldTarget("#studio") == nil)
        #expect(ClubFieldTarget("@anycreative#hq") == nil)
        #expect(ClubFieldTarget("@~studio") == nil)
        #expect(ClubFieldTarget("~a~b") == nil)
        #expect(ClubFieldTarget.parseError("") == .empty)
        #expect(ClubFieldTarget.parseError("   ") == .whitespace)
        #expect(ClubFieldTarget.parseError(" ~hq") == .whitespace)
        #expect(ClubFieldTarget.parseError("~hq ") == .whitespace)
        #expect(ClubFieldTarget.parseError(" #hq") == .whitespace)
        #expect(ClubFieldTarget.parseError("#hq") == .roomHash)

        // presence.List 自動検出と明示ターゲット固定・join_token 解決契約
        let autoCfg = ClubFieldConfig.resolve(arguments: ["dark-night"], environment: [:])
        #expect(autoCfg.enabled)
        #expect(autoCfg.isAutoDiscover)
        #expect(autoCfg.pinnedTarget == nil)
        #expect(autoCfg.target == .defaultHq)
        #expect(autoCfg.joinToken == nil)

        let pinnedEnvCfg = ClubFieldConfig.resolve(
            arguments: ["dark-night"],
            environment: [
                "DARK_NIGHT_FIELD_TARGET": "@anycreative~hq",
                "CLUB_FIELD_JOIN_TOKEN": "secret-club-jwt",
            ]
        )
        #expect(!pinnedEnvCfg.isAutoDiscover)
        #expect(pinnedEnvCfg.pinnedTarget?.canonical == "@anycreative~hq")
        #expect(pinnedEnvCfg.target.canonical == "@anycreative~hq")
        #expect(pinnedEnvCfg.joinToken == "secret-club-jwt")
        #expect(!String(reflecting: pinnedEnvCfg).contains("secret-club-jwt"))

        let pinnedCliCfg = ClubFieldConfig.resolve(
            arguments: ["dark-night", "--field", "〜hq", "--field-token", "cli-override-jwt"],
            environment: [
                "DARK_NIGHT_FIELD_TARGET": "@anycreative~hq",
                "DARK_NIGHT_FIELD_TOKEN": "env-dn-jwt",
                "CLUB_FIELD_JOIN_TOKEN": "secret-club-jwt",
            ]
        )
        #expect(!pinnedCliCfg.isAutoDiscover)
        #expect(pinnedCliCfg.pinnedTarget?.canonical == "~hq")
        #expect(pinnedCliCfg.joinToken == "cli-override-jwt")
        #expect(!String(reflecting: pinnedCliCfg).contains("cli-override-jwt"))

        let emptyTokenCfg = ClubFieldConfig.resolve(
            arguments: ["dark-night"],
            environment: ["CLUB_FIELD_JOIN_TOKEN": "   "]
        )
        #expect(emptyTokenCfg.joinToken == nil)

        // presence.List 応答の自動選択: owner == "" (~hq) 最優先、無ければ fields[0]、空/不正なら nil
        let discoveredLocal = ClubFieldProtocol.parseAndSelectListedField(
            Data(#"{"fields":[{"owner":"anycreative","name":"shared"},{"owner":"","name":"hq"}]}"#.utf8)
        )
        #expect(discoveredLocal?.canonical == "~hq")

        let discoveredFirstOwned = ClubFieldProtocol.parseAndSelectListedField(
            Data(#"{"fields":[{"owner":"","name":"hq "},{"owner":"","name":"bad name"},{"owner":"","name":"bad#room"},{"owner":"anycreative","name":"hq"}]}"#.utf8)
        )
        #expect(discoveredFirstOwned?.canonical == "@anycreative~hq")

        #expect(ClubFieldProtocol.parseAndSelectListedField(Data(#"{"fields":[]}"#.utf8)) == nil)
        #expect(ClubFieldProtocol.parseAndSelectListedField(Data("invalid".utf8)) == nil)

        // FieldSSOTSnapshot 投影 & muted 除外のエネルギー合成
        let slots: [String: SlotState] = [
            "sound.guitar": SlotState(
                rev: 2,
                payload: Data(#"{"active":"Dublin","level":0.6,"peak":0.8,"muted":false,"voices":3}"#.utf8)
            ),
            "sound.bass": SlotState(
                rev: 1,
                payload: Data(#"{"active":"Sub","level":0.9,"peak":1.0,"muted":true,"voices":1}"#.utf8)
            ),
            "sound.drums": SlotState(
                rev: 4,
                payload: Data(#"{"active":"909","level":0.8,"peak":0.95,"muted":false,"voices":4}"#.utf8)
            ),
            ".pulse": SlotState(
                rev: 5,
                payload: Data(#"{"bpm":126.0,"playing":true,"story_beat":16.0}"#.utf8)
            ),
            "vision.camera": SlotState(rev: 3, payload: Data(#"{"rig":"stage"}"#.utf8)),
            "vision.light": SlotState(
                rev: 7,
                payload: Data(#"{"ceiling":2.2,"floor":0.5,"blackout":false,"released":false}"#.utf8)
            ),
            ".cue": SlotState(
                rev: 9,
                payload: Data(#"{"seq":41,"kind":"drop","label":"ladyland"}"#.utf8)
            ),
        ]
        let snap = FieldSSOTSnapshot.extract(from: slots, hasLiveCue: false)
        #expect(snap.stems[.guitar]?.active == "Dublin")
        #expect(snap.stems[.bass]?.muted == true)
        #expect(abs(snap.synthesizedEnergyPeak - 0.95) < 1e-5)
        // guitar=0.6, drums=0.8 (2 audible), bass=muted(0.0), kbd=absent(0.0)
        // active_rms = sqrt((0.36+0.64)/2) = sqrt(0.5) ≈ 0.70710678
        // band_rms   = sqrt((0.36+0.64)/4) = 0.5
        // expected   = 0.65 * 0.70710678 + 0.35 * 0.5 ≈ 0.6346194
        #expect(abs(snap.synthesizedEnergyRMS - 0.6346194) < 1e-4)
        #expect(snap.hasMusicalSignal)

        // 古い snapshot .cue のみ残っている空 Field では hasMusicalSignal == false になり Demo:124BPM を潰さない
        let staleCueOnly: [String: SlotState] = [
            ".cue": SlotState(rev: 3, payload: Data(#"{"seq":12,"kind":"drop","label":"ladyland"}"#.utf8))
        ]
        let staleSnap = FieldSSOTSnapshot.extract(from: staleCueOnly, hasLiveCue: false)
        #expect(staleSnap.cue?.seq == 12)
        #expect(!staleSnap.hasMusicalSignal)
        let liveCueSnap = FieldSSOTSnapshot.extract(from: staleCueOnly, hasLiveCue: true)
        #expect(liveCueSnap.hasMusicalSignal)

        #expect(snap.pulse?.bpm == 126.0)
        #expect(snap.pulse?.playing == true)
        #expect(snap.camera?.rig == "stage")
        #expect(snap.light?.ceiling == 2.2)
        #expect(snap.cue?.seq == 41)

        // エコーループ抑止・部分吸収・単調増加 Cue seq
        var tracker = DarkNightFieldSyncTracker()
        let state = VisionOutboundState(
            cameraRig: "wide",
            ceiling: 4.75,
            floor: 0.64,
            density: 1.0,
            accentMix: 0.35,
            blackout: false,
            released: false
        )
        // カメラだけ外部 snapshot ("stage") から引き継ぎ、照明はローカル override (4.75) を優先
        var inheritedState = state
        inheritedState.cameraRig = "stage"
        tracker.absorbExternalCamera(rig: "stage", rev: 1)

        let diff = tracker.planVisionDiff(current: inheritedState)
        #expect(diff.count == 1)
        #expect(diff[0].slot == "vision.light")

        // 33ms コアレス窓中に連続ノブが動いても、送信保留中は tracker を進めず最終値 (ceiling=1.5) が確実に送出されること
        var dragged = inheritedState
        dragged.ceiling = 2.8
        #expect(tracker.hasUncommittedContinuousLightDiff(current: dragged))
        dragged.ceiling = 1.5
        dragged.cameraRig = "orbit"
        // コアレス中でも離散カメラ変更は即時取り出せ、連続ライト変更は flush 時に最終値 1.5 で取り出せる
        let immediateDuringCoalesce = tracker.planImmediateVisionDiff(current: dragged)
        #expect(immediateDuringCoalesce.count == 1)
        #expect(immediateDuringCoalesce[0].slot == "vision.camera")
        #expect(tracker.hasUncommittedContinuousLightDiff(current: dragged))
        let flushedLight = tracker.planContinuousLightDiff(current: dragged)
        #expect(flushedLight?.slot == "vision.light")
        #expect(!tracker.hasUncommittedContinuousLightDiff(current: dragged))

        // Slave.setBytes が return 前に watcher を起床させるレースの検証:
        // in-flight 中に到着した rev=8 と rev=9 を保留し、rev=8 の確定記録後に drain すると rev=8 (自己エコー) は破棄され rev=9 のみ受理される
        tracker.beginOutboundVisionSet()
        #expect(tracker.hasInFlightVisionSets)
        let earlyDecision = tracker.evaluateOrDeferIncomingVision(slot: "vision.light", rev: 8)
        let externalEarly = tracker.evaluateOrDeferIncomingVision(slot: "vision.light", rev: 9)
        #expect(earlyDecision == .deferred)
        #expect(externalEarly == .deferred)
        let acceptedAfterConfirm = tracker.completeOutboundVisionSet(confirmedSlot: "vision.light", confirmedRev: 8)
        #expect(!tracker.hasInFlightVisionSets)
        #expect(acceptedAfterConfirm == [.init(slot: "vision.light", rev: 9)])

        let cue1 = tracker.planCue(kind: "drop", remoteSeq: snap.cue?.seq)
        #expect(cue1.seq == 42)
        let cue2 = tracker.planCue(kind: "build", remoteSeq: 5)
        #expect(cue2.seq == 43)
    }

    // MARK: - REQ-WIN-004: NightEngineBridge (Rust night-ffi 静止起動 & Blackout ノブ保護 & 72B DNVP & Port 7889)

    @MainActor
    @Test func reqWin004NightEngineBridgeStandbyAndBlackoutKnobProtection() {
        let appState = DarkNightAppState(fieldConfig: ClubFieldConfig(enabled: false, address: .defaultValue, target: .defaultHq))
        #expect(appState.visionProTargetPort == 7889)

        let engine = NightEngineBridge()
        let dnvp = engine.encodeDNVP(seq: 7, flashSeq: 1)
        #expect(dnvp?.count == 72)
        #expect(!engine.isStoryPlaying)
        #expect(!engine.isDemoEnabled)
        #expect(engine.activeCameraIndex == 0)
        #expect(engine.activeCameraRig == "wide")
        #expect(!engine.isBlackout)
        #expect(!engine.hasLightingOverride)

        engine.advanceFrame(nowSec: 0.0)
        let wideBuffers = engine.fillCameraBuffers(aspect: 16.0 / 9.0)
        #expect(wideBuffers != nil)

        engine.setCameraRig("stage")
        #expect(engine.activeCameraIndex == 2)
        #expect(engine.activeCameraRig == "stage")
        engine.advanceFrame(nowSec: 0.0)
        let stageBuffers = engine.fillCameraBuffers(aspect: 16.0 / 9.0)
        #expect(stageBuffers != nil)
        #expect(wideBuffers?.uniforms != stageBuffers?.uniforms)

        // Lnx Create からの vision.light (ceiling=4.75 -> K1=1.0) と Blackout ON 保護
        _ = engine.applyVisionLight(
            FieldVisionLight(ceiling: 4.75, floor: 0.8, density: nil, accentMix: nil, blackout: false, released: false),
            nowSec: 1.0
        )
        #expect(engine.hasLightingOverride)
        #expect(abs(engine.effectiveKnob(1) - 1.0) < 1e-4)

        _ = engine.applyVisionLight(
            FieldVisionLight(ceiling: 0.0, floor: 0.0, density: nil, accentMix: nil, blackout: true, released: false),
            nowSec: 1.2
        )
        #expect(engine.isBlackout)
        #expect(abs(engine.effectiveKnob(1) - 1.0) < 1e-4)
    }

    // MARK: - REQ-WIN-005: カラー絵文字ゼロ & CreoUI (CreoIconName) ベクタアイコン統一

    @Test func reqWin005CreoUiIconsReplaceAllColorEmojis() throws {
        for stage in WorkspaceStage.allCases {
            #expect(!stage.creoIcon.path.isEmpty)
        }
        for tab in RightInspectorTab.allCases {
            #expect(!tab.creoIcon.path.isEmpty)
        }
        for part in BandPart.allCases {
            #expect(!part.creoIcon.path.isEmpty)
        }
        let allNodes: [ComposeNodeID] = [
            .ceilingGrid, .floorAndFog, .pattern, .cameraRig,
            .visionLight, .visionCamera, .fieldSSOT,
        ] + BandPart.allCases.map(ComposeNodeID.soundStem)
        for node in allNodes {
            #expect(!node.creoIcon.path.isEmpty)
        }

        // macos/Sources 配下の全 Swift ファイルにカラー絵文字が 1 文字も残っていないことを機械検証
        // (`isEmojiPresentation == false` でも AppleColorEmojiUI にフォールバックする SMP emoji U+1F000.. や VS16 U+FE0F / Keycap U+20E3 を網羅)
        let isColorEmojiScalar: (Unicode.Scalar) -> Bool = { scalar in
            scalar.properties.isEmojiPresentation
                || scalar.value == 0xFE0F
                || scalar.value == 0x20E3
                || (scalar.properties.isEmoji && scalar.value >= 0x1F000)
        }
        #expect("🏛".unicodeScalars.contains(where: isColorEmojiScalar))
        #expect("⚠️".unicodeScalars.contains(where: isColorEmojiScalar))
        #expect("🎸".unicodeScalars.contains(where: isColorEmojiScalar))
        #expect(!"▶".unicodeScalars.contains(where: isColorEmojiScalar))
        #expect(!"■".unicodeScalars.contains(where: isColorEmojiScalar))

        let sourcesDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("Sources")
        let enumerator = try #require(FileManager.default.enumerator(at: sourcesDir, includingPropertiesForKeys: nil))
        var swiftFileCount = 0
        for case let fileURL as URL in enumerator where fileURL.pathExtension == "swift" {
            swiftFileCount += 1
            let text = try String(contentsOf: fileURL, encoding: .utf8)
            let offending = text.unicodeScalars.filter(isColorEmojiScalar)
            #expect(
                offending.isEmpty,
                "Color emoji found in \(fileURL.lastPathComponent): \(offending.map(String.init))"
            )
        }
        #expect(swiftFileCount >= 10)
    }

    // MARK: - REQ-MLAB-001..003: Arturia MiniLab mkII Gear VM FFI & lnx 認可仮想ポート検証

    @Test func reqMlab001AuthorizedPortsFilterStrictLnxPrefix() throws {
        let json = """
        {
          "gear_id": "minilab",
          "profile_id": "minilab",
          "name": "Arturia MiniLab mkII",
          "present": true,
          "assignment": { "client_id": "dark-night", "revision": 3, "expected": true },
          "phase": "active",
          "lease": { "session_id": "sess-1", "token": "boot:20" },
          "controls": [],
          "native_ports": {
            "inputs": [
              "Arturia MiniLab mkII",
              "Lnx/ladyland/boot:20/111 | Arturia MiniLab mkII",
              "Lnx/dark-night/boot:19/111 | Arturia MiniLab mkII",
              "Lnx/dark-night/boot:20/3589898850 | Arturia MiniLab mkII"
            ],
            "outputs": [
              "Arturia MiniLab mkII",
              "Lnx/dark-night/boot:20/663654761 | Arturia MiniLab mkII"
            ]
          }
        }
        """
        let rawAndAuthorized = try JSONDecoder().decode(
            LnxClient.GearView.self,
            from: Data(json.utf8)
        )

        let resolved = DarkNightLnxLink.authorizedPorts(
            in: rawAndAuthorized,
            sessionID: "sess-1",
            clientID: "dark-night"
        )
        #expect(resolved?.leaseToken == "boot:20")
        #expect(resolved?.inputs == ["Lnx/dark-night/boot:20/3589898850 | Arturia MiniLab mkII"])
        #expect(resolved?.output == "Lnx/dark-night/boot:20/663654761 | Arturia MiniLab mkII")

        // 別セッションの lease は必ず nil
        #expect(
            DarkNightLnxLink.authorizedPorts(
                in: rawAndAuthorized,
                sessionID: "sess-other",
                clientID: "dark-night"
            ) == nil
        )
    }

    @Test func reqMlab002And003MiniLabFfiVmDecodesRelativeEncodersBanksAndDiffsLedSysex() {
        let engine = NightEngineBridge()
        engine.resetMiniLabSession()

        // 初回 Working Memory GET バーストはすべて cmd = 0x01 (非破壊 GET)
        let probes = engine.miniLabProbeBurst()
        #expect(probes.count > 16)
        for frame in probes {
            #expect(frame.first == 0xF0)
            #expect(frame.last == 0xF7)
            #expect(frame[6] == 0x01)
            #expect(frame[7] == 0x00)
        }

        // 初回 LED 同期は 16 パッドすべて、直後の再呼び出しは差分 0 フレーム
        let initialLeds = engine.pullMiniLabLEDSysEx()
        #expect(initialLeds.count == 16)
        #expect(engine.pullMiniLabLEDSysEx().isEmpty)

        // Enc 1 (CC 112, Relative #1): 初期値 0.75 から -2 ticks (val=62) で滑らかに減少し 0.5 へジャンプしない
        // 同時に手動 Override 発生により Pad 8 (ReleaseOverrides) LED 1 箇所だけが Yellow へ差分点灯する
        let outRel = engine.ingestGearMIDI(gearKind: .minilab, bytes: [0xB0, 112, 62], nowSec: 1.0)
        #expect(outRel.surfaceChanged)
        let k1 = engine.effectiveKnob(1)
        #expect(k1 > 0.70 && k1 < 0.75)
        let overrideDiff = engine.pullMiniLabLEDSysEx()
        #expect(overrideDiff.count == 1)
        #expect(overrideDiff[0][9] == 0x77)
        #expect(overrideDiff[0][10] == 0x05) // Yellow

        // Bank 1 Pad 3 (ch 10 = 0x99, Note 38) -> Camera 3 ("stage") へ切替 & 差分 LED は旧/新カメラの 2 フレームのみ
        let outCam = engine.ingestGearMIDI(gearKind: .minilab, bytes: [0x99, 38, 100], nowSec: 1.1)
        #expect(outCam.surfaceChanged)
        #expect(outCam.cameraSelected)
        #expect(engine.activeCameraIndex == 2)
        let camDiff = engine.pullMiniLabLEDSysEx()
        #expect(camDiff.count == 2)

        // ch 1 (0x90) の Note 38 (Oct -2 の 25鍵 D1) はカメラパッドを誤発火させない
        let outKey = engine.ingestGearMIDI(gearKind: .minilab, bytes: [0x90, 38, 100], nowSec: 1.2)
        #expect(!outKey.cameraSelected)
        #expect(engine.activeCameraIndex == 2)

        // Bank 2 Pad 12 (Switched CC 25) -> Luau パターン #3 をダイレクト選択
        let outPat = engine.ingestGearMIDI(gearKind: .minilab, bytes: [0xB0, 25, 127], nowSec: 1.3)
        #expect(outPat.patternChanged)
        #expect(engine.activePatternIndex == 3)

        // Quiesce で全 16 パッド OFF (0x00) フレームを返す
        let offFrames = engine.quiesceMiniLabSysEx()
        #expect(offFrames.count == 16)
        #expect(offFrames.allSatisfy { $0.count == 12 && $0[10] == 0x00 })

        // Quiesce 非経由の切断復帰 (resetMiniLabSession) でも押下中ラッチがクリアされ、再押下が即座に通る
        _ = engine.ingestGearMIDI(gearKind: .minilab, bytes: [0xB0, 25, 127], nowSec: 1.4)
        engine.resetMiniLabSession()
        let outAfterReset = engine.ingestGearMIDI(gearKind: .minilab, bytes: [0xB0, 25, 127], nowSec: 1.5)
        #expect(outAfterReset.patternChanged)
    }

    @Test @MainActor func reqMlab001AppStateStopAndWaitCompletesCleanly() async {
        let state = DarkNightAppState(
            fieldConfig: ClubFieldConfig(enabled: false, address: .defaultValue, target: .defaultHq)
        )
        await state.stopAndWait()
        // 2 回目の呼び出しも冪等に即完了する
        await state.stopAndWait()
    }

    // MARK: - REQ-MLAB-004: 案β (上部 112 灯空間俯瞰 + downEdge MiniLab mkII コンソール状態・テレメトリ同期)

    @Test func reqMlab004PlanBetaConsoleStateOctaveKeybedAndTelemetrySync() {
        var console = MiniLabConsoleState()
        #expect(console.dockExpanded)
        #expect(console.keybedExpanded)
        #expect(!console.padBank2Active)
        #expect(console.octaveOffset == 0)
        #expect(console.baseMidiNote == 48) // C3

        // 25鍵 (C3..C5) は白鍵 15 + 黒鍵 10 = 25 鍵構成
        let whites = (0..<MiniLabConsoleState.keyCount).filter { !MiniLabConsoleState.isBlackKey(offsetIn25: $0) }
        let blacks = (0..<MiniLabConsoleState.keyCount).filter { MiniLabConsoleState.isBlackKey(offsetIn25: $0) }
        #expect(whites.count == 15)
        #expect(blacks.count == 10)

        // Oct - / Oct + は -2..+2 (C1=24 .. C5=72 起点) にクランプ
        console.stepOctave(-5)
        #expect(console.octaveOffset == -2)
        #expect(console.baseMidiNote == 24)
        console.stepOctave(10)
        #expect(console.octaveOffset == 2)
        #expect(console.baseMidiNote == 72)
        console.stepOctave(-2)
        #expect(console.baseMidiNote == 48)

        // 25鍵折りたたみトグル・3D Field 投影ペイン開閉トグル・ドック最小化トグル
        #expect(console.fieldPreviewExpanded)
        console.toggleFieldPreview()
        #expect(!console.fieldPreviewExpanded)
        console.toggleFieldPreview()
        #expect(console.fieldPreviewExpanded)
        console.toggleKeybed()
        #expect(!console.keybedExpanded)
        console.toggleKeybed()
        #expect(console.keybedExpanded)
        console.toggleDock()
        #expect(!console.dockExpanded)
        console.toggleDock()
        #expect(console.dockExpanded)

        // NightEngineBridge 経由の実機テレメトリ (KeyOn / PitchBend / Mod / Bank 2 自動追従) + 112灯空間俯瞰 sRGB
        let engine = NightEngineBridge()
        engine.advanceFrame(nowSec: 0.5)
        let overviewLit = engine.ceilingOverviewRGB112()
        #expect(overviewLit.count == 336)
        #expect(overviewLit.contains(where: { $0 > 0 }))

        engine.setBlackout(true)
        engine.advanceFrame(nowSec: 0.6)
        let overviewDark = engine.ceilingOverviewRGB112()
        #expect(overviewDark.allSatisfy { $0 == 0 })
        engine.setBlackout(false)

        // 実機からの押鍵 C4 (60), Pitch Max (+1.0), Mod (100/127), Bank 2 Pad 11 (CC 24 = 127)
        _ = engine.ingestGearMIDI(
            gearKind: .minilab,
            bytes: [0x90, 60, 110, 0xE0, 0x7F, 0x7F, 0xB0, 1, 100, 0xB0, 24, 127],
            nowSec: 1.0
        )
        let t1 = engine.miniLabTelemetry()
        console.applyEngineTelemetry(t1)
        #expect(console.heldMidiNotes.contains(60))
        #expect(console.pitchBendBipolar > 0.98)
        #expect(abs(console.modStripUnit - (100.0 / 127.0)) < 0.01)
        #expect(console.padBank2Active)

        // KeyOff とセッションリセットで保持ノートと Pitch Bend がクリアされる
        _ = engine.ingestGearMIDI(gearKind: .minilab, bytes: [0x80, 60, 0], nowSec: 1.1)
        console.applyEngineTelemetry(engine.miniLabTelemetry())
        #expect(!console.heldMidiNotes.contains(60))

        engine.resetMiniLabSession()
        console.applyEngineTelemetry(engine.miniLabTelemetry())
        #expect(console.heldMidiNotes.isEmpty)
        #expect(abs(console.pitchBendBipolar) < 0.001)
    }

    @MainActor
    @Test func reqMlab004AppStateVirtualConsoleAndSpatialOverviewLiveSync() async {
        let appState = DarkNightAppState(
            fieldConfig: ClubFieldConfig(enabled: false, address: .defaultValue, target: .defaultHq)
        )
        #expect(appState.shell.workspaceStage == .compose)
        #expect(appState.ceilingOverviewRGB.count == NightEngineBridge.ceilingOverviewByteCount)
        let baselineSum = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        #expect(baselineSum > 0)

        // 1. 仮想 25 鍵の押下・解放が Rust MiniLabVm テレメトリと AccentMix / 112灯俯瞰へ即反映される
        appState.pressVirtualMiniLabKey(60, velocity: 112)
        #expect(appState.miniLabConsole.heldMidiNotes.contains(60))
        appState.releaseVirtualMiniLabKey(60)
        #expect(!appState.miniLabConsole.heldMidiNotes.contains(60))

        // 2. Pitch ストリップ = 案1 光のテンション・ベンド (ノブ Override 非汚染・上=増光氷青・下=減光アンバー・バネ復帰 0.0) & Mod ストリップ (ラッチ保持 -> K4 Floor)
        appState.releaseOverrides()
        appState.selectPattern(nil) // Origin 5-color procedural rig で純粋な色温度シフトを計測
        let neutralSum = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        let neutralVision = appState.engine.outboundVisionState()
        #expect(!appState.hasLightingOverride)
        #expect(neutralVision.released)

        let revBeforePitch = appState.renderRevision
        appState.setVirtualPitchBend(1.0)
        #expect(appState.renderRevision > revBeforePitch)
        #expect(abs(appState.miniLabConsole.pitchBendBipolar - 1.0) < 0.02)
        #expect(!appState.hasLightingOverride) // Pitch ベンドはどのノブの Override フラグも汚さない
        let upSum = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        let upR = stride(from: 0, to: appState.ceilingOverviewRGB.count, by: 3).reduce(0) { $0 + Int(appState.ceilingOverviewRGB[$1]) }
        let upB = stride(from: 2, to: appState.ceilingOverviewRGB.count, by: 3).reduce(0) { $0 + Int(appState.ceilingOverviewRGB[$1]) }
        #expect(upSum > neutralSum)
        #expect(upB > upR)
        let upVision = appState.engine.outboundVisionState()
        #expect(upVision.ceiling > neutralVision.ceiling * 2.0)
        #expect(!upVision.released) // 受信ピアが bent ceiling を適用できるようベンド中のみ released=false

        appState.setVirtualPitchBend(-1.0)
        let downSum = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        let downR = stride(from: 0, to: appState.ceilingOverviewRGB.count, by: 3).reduce(0) { $0 + Int(appState.ceilingOverviewRGB[$1]) }
        let downB = stride(from: 2, to: appState.ceilingOverviewRGB.count, by: 3).reduce(0) { $0 + Int(appState.ceilingOverviewRGB[$1]) }
        #expect(downSum > 0 && downSum < neutralSum)
        #expect(downR > downB)
        let downVision = appState.engine.outboundVisionState()
        #expect(downVision.ceiling < neutralVision.ceiling * 0.3)
        #expect(!downVision.released)

        appState.setVirtualPitchBend(0.0)
        #expect(abs(appState.miniLabConsole.pitchBendBipolar) < 0.01)
        let returnedVision = appState.engine.outboundVisionState()
        #expect(abs(returnedVision.ceiling - neutralVision.ceiling) < 1e-4)
        #expect(returnedVision.released) // 指を離すと released=true へ復帰

        // Pitch ベンド保持中に Story 再生開始・頭出し (clear_manual_overrides) された場合も SSOT から 0.0 / released=true へ揃う
        appState.setVirtualPitchBend(1.0)
        #expect(appState.miniLabConsole.pitchBendBipolar > 0.95)
        appState.rewindStory()
        #expect(abs(appState.miniLabConsole.pitchBendBipolar) < 0.001)
        #expect(appState.engine.outboundVisionState().released)
        appState.selectPattern(0)

        appState.setVirtualModStrip(0.8)
        #expect(abs(appState.miniLabConsole.modStripUnit - 0.8) < 0.02)
        #expect(abs(appState.knobValues[3] - 0.8) < 0.02)

        // 3. ロータリーエンコーダ (Coarse / Fine / Shift+Enc1 -> K8 MasterDimmer / Push -> Release & NextPat)
        let ceilBefore = appState.knobValues[0]
        appState.nudgeMiniLabEncoder(index0Based: 0, deltaTicks: 2)
        #expect(abs(appState.knobValues[0] - (ceilBefore + 0.03)) < 1e-4)

        let ceilBeforeFine = appState.knobValues[0]
        appState.nudgeMiniLabEncoder(index0Based: 8, deltaTicks: -2)
        #expect(abs(appState.knobValues[0] - (ceilBeforeFine - 0.01)) < 1e-4)

        appState.miniLabConsole.toggleShift()
        let dimBefore = appState.knobValues[7]
        appState.nudgeMiniLabEncoder(index0Based: 0, deltaTicks: -4)
        #expect(abs(appState.knobValues[7] - (dimBefore - 0.06)) < 1e-4)
        let resoBefore = appState.knobValues[6]
        appState.nudgeMiniLabEncoder(index0Based: 8, deltaTicks: 2) // Shift + Enc 9 = K7 coarse (0.015/tick)
        #expect(abs(appState.knobValues[6] - (resoBefore + 0.03)) < 1e-4)
        appState.miniLabConsole.toggleShift()

        #expect(appState.hasLightingOverride)
        appState.triggerMiniLabEncoderPush(index0Based: 0) // Enc 1 Push = ReleaseOverrides
        #expect(!appState.hasLightingOverride)

        let patBeforePush = appState.activePatternIndex
        appState.triggerMiniLabEncoderPush(index0Based: 8) // Enc 9 Push = Next Pattern
        #expect(appState.activePatternIndex == (patBeforePush + 1) % appState.engine.patternCount)

        // 4. Bank 2 パッドで Luau パターン直選、Bank 1 パッドでカメラ・Cue・Blackout が 112灯俯瞰へ即同期
        appState.miniLabConsole.togglePadBank()
        #expect(appState.miniLabConsole.padBank2Active)
        appState.triggerMiniLabPad(slot0To7: 4)
        #expect(appState.activePatternIndex == 4)

        appState.miniLabConsole.togglePadBank()
        #expect(!appState.miniLabConsole.padBank2Active)
        appState.triggerMiniLabPad(slot0To7: 2) // Pad 3 = Stage cam
        #expect(appState.activeCameraIndex == 2)

        appState.selectPattern(2) // 03_radial_ripple (P7 Cue Burst shockwave pattern)
        let preCueOverview = appState.ceilingOverviewRGB
        appState.triggerMiniLabPad(slot0To7: 6) // Pad 7 = SendCue ("drop")
        #expect(appState.ceilingOverviewRGB != preCueOverview)

        // 5. Compose 時間進行 (tickComposeOverview): Flash ピーク後に時間経過で減衰し固まらないこと
        appState.selectPattern(0)
        appState.tickComposeOverview(atSec: 10.0)
        let steadyBeforeFlash = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        appState.engine.triggerFlash(nowSec: 10.0)
        appState.tickComposeOverview(atSec: 10.01)
        let flashPeakSum = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        #expect(flashPeakSum > steadyBeforeFlash)
        appState.tickComposeOverview(atSec: 13.0)
        let decayedAfterFlash = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        #expect(decayedAfterFlash < flashPeakSum)

        // 6. 複数 ch 同音保持 (SF-03) と Quiesce / USB 抜去切断時のコンソール押鍵・Pitch テンション復帰
        let ceilBeforeHold = appState.engine.outboundVisionState().ceiling
        appState.processGearMIDIPacket(
            gearKind: .minilab,
            bytes: [0x90, 60, 100, 0x91, 60, 100, 0x80, 60, 0, 0xE0, 0x7F, 0x7F]
        )
        #expect(appState.miniLabConsole.heldMidiNotes.contains(60))
        #expect(appState.miniLabConsole.pitchBendBipolar > 0.95)
        #expect(appState.engine.outboundVisionState().ceiling > ceilBeforeHold * 2.0)
        _ = appState.lnxLink.onBuildQuiesceFrames?(DarkNightLnxLink.minilabGearID)
        #expect(appState.miniLabConsole.heldMidiNotes.isEmpty)
        #expect(abs(appState.miniLabConsole.pitchBendBipolar) < 0.001)
        #expect(abs(appState.engine.outboundVisionState().ceiling - ceilBeforeHold) < 1e-4)

        appState.pressVirtualMiniLabKey(64)
        #expect(appState.miniLabConsole.heldMidiNotes.contains(64))
        appState.lnxLink.onGearDetached?(DarkNightLnxLink.minilabGearID)
        #expect(appState.miniLabConsole.heldMidiNotes.isEmpty)

        // 7. 実機 Working Memory で Mod が CC 11 へ変更されても、画面の仮想 Mod ストリップは機能する (SF-R2-03)
        appState.processGearMIDIPacket(
            gearKind: .minilab,
            bytes: [0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x03, 0x40, 0x0B, 0xF7]
        )
        appState.setVirtualModStrip(0.90)
        #expect(abs(appState.miniLabConsole.modStripUnit - 0.90) < 0.02)
        #expect(abs(appState.knobValues[3] - 0.90) < 0.02)

        // 8. Mix / Produce ステージでもカメラ・Blackout 切替で Bank 1 padLEDColors が即時更新される (MB-R2-01)
        appState.shell.selectStage(.mix, openLeftPeek: false)
        let pad1Before = appState.padLEDColors[1]
        appState.selectCameraIndex(1) // Crowd cam -> Pad 2 turns White
        #expect(appState.padLEDColors[1] != pad1Before)
        appState.shell.selectStage(.compose, openLeftPeek: false)

        // 9. 完全静止状態の Compose (Story/Demo/Field音楽信号OFF・減衰完了後) では 20Hz タイマー tick が objectWillChange も renderRevision も動かさない
        appState.selectPattern(0)
        appState.tickComposeOverview(atSec: 60.0)
        let revAtIdle = appState.renderRevision
        var publishCount = 0
        let cancellable = appState.objectWillChange.sink { _ in publishCount += 1 }
        appState.tickComposeOverviewIfActive(nowSec: 60.05)
        appState.tickComposeOverviewIfActive(nowSec: 60.10)
        cancellable.cancel()
        #expect(publishCount == 0)
        #expect(appState.renderRevision == revAtIdle)

        // 実機からの静的な中央 Pitch [0xE0, 0x00, 0x40] 受信では不要な減衰アニメーション窓を開かない (SF-R3-01)
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0xE0, 0x00, 0x40])
        #expect(!appState.isComposeMotionActive(nowSec: 60.20))

        // 10. Story 再生中は演出上の暗転区間 (showcase_32s: 23.65s ON -> 24.00s OFF) でも Compose tick が止まらず復帰する (MB-R3-01)
        appState.engine.setStoryPlaying(true, nowSec: 0.0)
        appState.tickComposeOverview(atSec: 0.0)
        #expect(appState.isStoryPlaying)
        appState.tickComposeOverviewIfActive(nowSec: 23.80)
        #expect(appState.isBlackout)
        appState.tickComposeOverviewIfActive(nowSec: 24.20)
        #expect(!appState.isBlackout)
        #expect(appState.ceilingOverviewRGB.contains(where: { $0 > 0 }))
        appState.engine.setStoryPlaying(false, nowSec: 24.20)

        // 11. 実機 Oct -2 での低音 C1 (note 24) 押鍵にコンソール OCT 表示が自動追従し、かつ実機 ch1 と仮想鍵盤の同音保持が干渉しない (SF-R3-01/02)
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0x90, 24, 100])
        #expect(appState.miniLabConsole.octaveOffset == -2)
        #expect(appState.miniLabConsole.baseMidiNote == 24)
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0x80, 24, 0, 0x90, 60, 100])
        #expect(appState.miniLabConsole.octaveOffset == -1) // [36..60] に note 60 が最小シフトで収まる
        appState.pressVirtualMiniLabKey(60)
        appState.releaseVirtualMiniLabKey(60) // 仮想鍵だけ離しても実機 ch1 の 60 は保持されたまま
        #expect(appState.miniLabConsole.heldMidiNotes.contains(60))
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0x80, 60, 0, 0x90, 96, 100])
        #expect(appState.miniLabConsole.octaveOffset == 2) // Oct +2 高音端 C7 (note 96) にも自動追従
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0x80, 96, 0])
        #expect(!appState.miniLabConsole.heldMidiNotes.contains(96))

        // 12. 実機分割 SysEx 受信途中に仮想鍵盤・仮想 Pitch を操作しても SysEx バッファが破棄されず、また ch16 パッド割当とも衝突しない (SF-R4-01/02)
        appState.selectCameraIndex(2) // Stage cam
        // Pad 1 (0x70) を Note mode (0x09), ch16 (0x0F), note 60 (0x3C) に設定しても仮想 C4 (60) はカメラ 0 に誤爆しない
        appState.processGearMIDIPacket(
            gearKind: .minilab,
            bytes: [
                0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x01, 0x70, 0x09, 0xF7,
                0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x02, 0x70, 0x0F, 0xF7,
                0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x03, 0x70, 0x3C, 0xF7,
            ]
        )
        // 分割 SysEx 前半 (Mod strip 0x40 の CC 番号応答の途中)
        appState.processGearMIDIPacket(
            gearKind: .minilab,
            bytes: [0xF0, 0x00, 0x20, 0x6B, 0x7F, 0x42, 0x02, 0x00, 0x03, 0x40]
        )
        appState.pressVirtualMiniLabKey(60)
        appState.setVirtualPitchBend(0.25)
        #expect(appState.activeCameraIndex == 2) // 仮想鍵 60 が Pad 1 カメラ 0 へ誤爆していないこと
        appState.releaseVirtualMiniLabKey(60)
        appState.setVirtualPitchBend(0.0)
        // 分割 SysEx 後半 (CC 12 = 0x0C, F7) -> 実機 CC 12 = 127 が Mod 1.0 として受理されること
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0x0C, 0xF7, 0xB0, 12, 127])
        #expect(abs(appState.miniLabConsole.modStripUnit - 1.0) < 0.01)

        // 13. Blackout ON からの実機 Pad 8 (ReleaseOverrides) が画面 Release と同様に Blackout も解除する (MB-R4-01)
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0x99, 40, 100]) // Pad 5 = Blackout ON
        #expect(appState.isBlackout)
        appState.processGearMIDIPacket(gearKind: .minilab, bytes: [0x99, 43, 100]) // Pad 8 = ReleaseOverrides
        #expect(!appState.isBlackout)

        // 14. 外部 vision.light (released: true) でも Compose 減衰窓が開き、0.35s 減衰が tick で最後まで進む
        appState.setKnob(1, value: 1.0)
        _ = appState.fieldLink.onExternalLightDirective?(
            FieldVisionLight(ceiling: nil, floor: nil, density: nil, accentMix: nil, blackout: false, released: true)
        )
        let immediatelyAfterExtRelease = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        appState.tickComposeOverviewIfActive(nowSec: appState.elapsedSec() + 1.5)
        let settledAfterExtRelease = appState.ceilingOverviewRGB.reduce(0) { $0 + Int($1) }
        #expect(settledAfterExtRelease < immediatelyAfterExtRelease)

        appState.triggerMiniLabPad(slot0To7: 4) // Pad 5 = Blackout ON -> 112灯すべて 0
        #expect(appState.isBlackout)
        #expect(appState.ceilingOverviewRGB.allSatisfy { $0 == 0 })

        await appState.stopAndWait()
    }

    // MARK: - CreoUI v0.40 (12 Themes Ichimi Bass + CUPillGroup) & F-20 Authenticated DNVP v2

    @MainActor
    @Test func reqCreoUiV040ThemesPillGroupAndAuthenticatedDnvpSync() async {
        // 1. CreoUI 12 テーマ (6 ファミリー: Mint / Sora / Tale / Ichimi Bass / Old School / Contrast)
        #expect(CreoTheme.all.count == 12)
        #expect(CreoThemeFamily.orderedForMenu.count == 6)
        #expect(CreoThemeFamily.ichimi.displayTitle == "Ichimi Bass")
        #expect(CreoThemeFamily.oldschool.displayTitle == "Old School")

        let store = DarkNightThemeStore()
        let prevFamily = store.family
        let prevApp = store.appearance
        store.family = .ichimi
        store.appearance = .dark
        #expect(store.resolvedTheme.id == "ichimi-dark")
        store.appearance = .light
        #expect(store.resolvedTheme.id == "ichimi-light")
        store.family = prevFamily
        store.appearance = prevApp

        // 2. Compose 上部カメラリグスイッチャの CUPillGroup レール構築と横断移動
        let rails = ComposeSpatialOverviewBar.cameraRigPillRails()
        #expect(rails.count == 1)
        #expect(rails[0].items.count == 4)
        #expect(CUPillGroupBehavior.nextEnabledID(in: rails, from: 0, delta: 1) == 1)
        #expect(CUPillGroupBehavior.nextEnabledID(in: rails, from: 3, delta: 1) == 0)

        // 3. F-20: DNVP HMAC-SHA256 共有鍵設定時は 88B (DNV\x02) 署名付きパケットを出力し、未署名・別鍵パケットを棄却する
        let appState = DarkNightAppState(
            fieldConfig: ClubFieldConfig(enabled: false, address: .defaultValue, target: .defaultHq)
        )
        appState.visionProSyncToken = ""
        let unsigned72 = appState.engine.encodeDNVP(seq: 1, flashSeq: 0)
        #expect(unsigned72?.count == NightEngineBridge.dnvpPacketBytes)

        appState.visionProSyncToken = "bunker-vision-pair-2026"
        let signed88 = appState.engine.encodeDNVP(seq: 2, flashSeq: 1)
        #expect(signed88?.count == NightEngineBridge.dnvpSignedPacketBytes)
        appState.visionProSyncToken = ""

        let rx = NightEngineBridge()
        #expect(rx.setDnvpSecret("bunker-vision-pair-2026"))
        if let u72 = unsigned72 {
            #expect(!rx.ingestDNVP(u72, nowSec: 1.0))
        }
        let wrongTx = NightEngineBridge()
        _ = wrongTx.setDnvpSecret("wrong-token")
        if let forged = wrongTx.encodeDNVP(seq: 999, flashSeq: 1) {
            #expect(!rx.ingestDNVP(forged, nowSec: 1.1))
        }
        if let s88 = signed88 {
            #expect(rx.ingestDNVP(s88, nowSec: 1.2))
        }

        await appState.stopAndWait()
    }
}
