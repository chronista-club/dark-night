// Action: mem_1CiDbnCiW33pxJQW5eHnut, mem_1CiFBbbFivLb24khkpd4qF
// Spec: docs/spec/12-shin-main-window-and-stages.md (REQ-WIN-001..REQ-WIN-005)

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
}
