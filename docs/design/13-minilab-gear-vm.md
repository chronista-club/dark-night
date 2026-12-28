# 13. Arturia MiniLab mkII Gear VM と 2 段クッション設計

> **Status**: Active（Status log 参照）
> **Related**: spec 12, spec 13, `mem_1CiTQercLpu5Vex4Qt4WcC`, `mem_1CiTW5x8kkWUp2iakRwvLG`, `mem_1CiTf3rTgYN4iLy6BPbxYm`, `mem_1CiU2EBX8fuNAidHsNn31x`, `chronista-club/lnx` PR #84 (`lnx/docs/design/10-minilab-gear-vm.md`)
> **対象**: `Cargo.toml`, `crates/night-core/Cargo.toml`, `crates/night-core/src/minilab_vm.rs`, `crates/night-core/src/lpd8_midi.rs`, `crates/night-core/src/control_patch.rs`, `crates/night-core/src/rig.rs`, `crates/night-ffi/src/lib.rs`, `crates/dark-night/src/lnx_bridge.rs`, `macos/Sources/DarkNightMacKit/DarkNightLnxLink.swift`, `macos/Sources/DarkNightMacKit/MiniLabConsoleModel.swift`, `macos/Sources/DarkNightMacKit/MiniLabConsoleView.swift`, `macos/Sources/DarkNightMac/main.swift`

## Abstract

spec 13 を実装するため、`chronista-club/lnx` の I/O ゼロ純粋クレート **`lnx-gear`（`lnx_gear::minilab` = クッション①、Quint & Lean 4 形式検証済み）** を `night-core` から参照・re-export し、`dark-night` 固有の空間演奏結線である **`control_patch`（クッション②）** と組み合わせることで、Rust CLI・macOS `DarkNight.app`（`CNightFFI` 経由）・visionOS（`-Z build-std` 純粋境界）および他アプリのすべてから単一の正本 Gear VM 実装を共有する。

## Architecture

```mermaid
flowchart TD
    HW["Arturia MiniLab mkII / AKAI LPD8 mk2"]
    LNX["lnx-server (nativeMIDI=true / IoFence)"]
    BRIDGE["DarkNightLnxLink.swift & lnx_bridge.rs\n(Lnx/dark-night/<lease_token>/... only)"]
    VM["クッション①: lnx_gear::minilab (re-exported via night_core::minilab_vm) & lpd8_midi\n(I/O ゼロ純粋 Gear VM — lnx/formal/{lean,quint} 正本検証)"]
    PATCH["クッション②: night_core::control_patch\n(GearControlEvent -> SpacePatchOutcome)"]
    ENGINE["NightVisionEngine / BunkerLiveApp\n(ControlSurfaceState + PatternBank + club-field ~hq)"]

    HW <-->|"物理 CoreMIDI 独占"| LNX
    LNX <-->|"仮想ポート受信 + SendMidi SysEx"| BRIDGE
    BRIDGE <-->|"raw MIDI bytes / SysEx frames"| VM
    VM -->|"GearControlEvent"| PATCH
    PATCH -->|"SpacePatchOutcome"| ENGINE
    ENGINE -->|"16-pad / 8-pad 論理 Rgb8"| VM
```

### 実機プローブ（FW `2.1.1`）で確定した Working Memory (`0x00`) マップ

`F0 00 20 6B 7F 42 <cmd: 01=GET | 02=SET> 00 <param> <ctrl> [<val>] F7`

| 物理要素 | `ctrl` ID | 既定 `p01` (mode) | 既定 `p02` (ch) | 既定 `p03` (CC/Note) | 既定 `p06` (option) |
|---|---|---|---|---|---|
| **Encoder 1** (回転 / Push / Shift回転) | `0x30` / `0x31` / `0x32` | `0x01`(CC) / `0x08`(SwCC) / `0x01`(CC) | `0x41` (Kbd ch) | `112` / `113` / `7` | `0x01` (**Rel #1**) / `0x01`(Gate) / `0x00`(Abs) |
| **Encoders 2..8** (上段) | `0x01, 0x02, 0x09, 0x0B, 0x0C, 0x0D, 0x0E` | `0x01` (CC) | `0x41` (Kbd ch) | `74, 71, 76, 77, 93, 73, 75` | `0x00` (Absolute) |
| **Encoder 9** (回転 / Push / Shift回転) | `0x33` / `0x34` / `0x35` | `0x01`(CC) / `0x08`(SwCC) / `0x01`(CC) | `0x41` (Kbd ch) | `114` / `115` / `116` | `0x01` (**Rel #1**) / `0x01`(Gate) / `0x00`(Abs) |
| **Encoders 10..16** (下段) | `0x03, 0x04, 0x0A, 0x05, 0x06, 0x07, 0x08` | `0x01` (CC) | `0x41` (Kbd ch) | `18, 19, 16, 17, 91, 79, 72` | `0x00` (Absolute) |
| **Mod / Pitch Strip** | `0x40` / `0x41` | `0x01`(CC) / `0x10`(Bend) | `0x41` (Kbd ch) | `CC 1` / PitchBend | `0x00` |
| **Pads 1..8** (Bank 1) | `0x70..0x77` | `0x09` (Note) | `0x09` (**ch 10**) | Note `36..43` | `0x01` (Gate) |
| **Pads 9..16** (Bank 2) | `0x78..0x7F` | `0x08` (Switched CC) | `0x41` (Kbd ch) | CC `22..29` | `0x01` (Gate) |
| **Pad LEDs 1..16** | `0x70..0x7F` (`param = 0x10`) | — | — | 色値 `{00,01,04,05,10,11,14,7F}` | Bank 1/2 独立保持 |

## Data Model & Implementation

1. **`lnx_gear::minilab`（`night_core::minilab_vm` re-export — クッション① SSOT）**:
   - Slice 3（`mem_1CiU2EBX8fuNAidHsNn31x`、`chronista-club/lnx` PR #84 @ `11735b32e6e196ca94d399e80b31cfae88a4eb0f`）にて、実機検証済みの `MiniLabVm` 一式と形式証明（`lnx/formal/lean/MiniLabCore.lean` 空公理 17 定理、`lnx/formal/quint/minilab_vm.qnt` 6 比較モード）を `lnx-gear` へ昇格し、`night_core::minilab_vm` および `night_core::lpd8_midi::Rgb8`（`= lnx_gear::Rgb`）を単一正本型の re-export に統一した（`dark-night/formal/` の重複コピーは撤去）。
   - `lnx-gear` は OS・ネットワーク・Tokio・CoreMIDI 依存を一切持たない（`club-kdl`, `serde`, `serde_json`, `sha1`, `thiserror` のみ）ため、`night-ffi` の `aarch64-apple-visionos` / `aarch64-apple-visionos-sim` `-Z build-std` クロスコンパイル境界を無傷で保つ。
   - `MiniLabLedColor`（8 色 enum）と `quantize_rgb_to_minilab(rgb: Rgb8) -> MiniLabLedColor`（`peak < 24 -> Off`、それ以外は `ch * 5 >= peak * 3` の 3-bit 優勢判定で `DarkNight` の全意味色を 8 色へ無浮動小数点で写像 — `lnx/formal/lean/MiniLabCore.lean` と完全同一式）。
   - `MiniLabEncoderMode`（`Absolute`, `Relative1` [64基準], `Relative2` [2の補数], `Relative3` [16基準]）。
   - `MiniLabVm`:
     - リース接続時に Working Memory 読み取りバースト `build_working_memory_probe_sysex()` を返却し、受信ストリーム中の `02 00 <param> <ctrl> <val>` から各エンコーダ・パッドの最新 `mode` / `ch` / `cc_or_note` / `option` を自動学習する。
     - メモリリコール SysEx（`F0 00 20 6B 7F 42 05 <slot> F7` 等）を検知したら `invalidate_led_shadow()` と再プローブ要求を発行し、ハードウェア LED の巻き戻りを自動修復する。
     - 25 鍵 Note On（`MiniLabVm::resolve_note_pad` における `PadSlotConfig::fixed_channel` で ch10 パッドと分離）の発音中 `(channel, note)` 集合を追跡し、`quiesce()` および `reset_session()`（`Quiesce` 非経由の USB 抜去復帰を含む）時に残存アクティブキーの `KeyOff` 排出と全押下ラッチの完全初期化を行って孤児ノートと初回押下欠落を防ぐ。
2. **`night_core::control_patch`（クッション②）**:
   - `GearControlEvent`（`KnobAbsolute`, `EncoderDelta`, `EncoderPush`, `PadPress`, `PadRelease`, `KeyOn`, `KeyOff`, `PitchBend`, `ModStrip`）。
   - `apply_gear_event_to_surface` -> `SpacePatchOutcome`:
     - Encoders `0..8`（および `Shift + Enc 1`=`7`, `Shift + Enc 9`=`6`）: コア空間軸 `1..8`（`KnobAbsolute` は `turn_knob`、`EncoderDelta` は `ticks * 0.015` で `nudge_knob`）。
     - Encoders `8..16`（下段 8 基）: コア空間 8 軸のファイン・トリム（Relative 時は `ticks * 0.005` の 1/3 微調整）。
     - `EncoderPush { index: 0, pressed: true }` (Enc 1 Push): `ReleaseOverrides`、`EncoderPush { index: 8, pressed: true }` (Enc 9 Push): 次 Luau パターンへステップ (`SpacePatchOutcome::StepPattern(1)`)。
     - Bank 1 `PadPress(0..8)`: 従来共通の `Camera 1..4`, `Blackout`, `Flash`, `SendCue`, `ReleaseOverrides`。
     - Bank 2 `PadPress(8..16)`: 同梱 Luau パターン `0..8` をダイレクト選択（Bank 2 の LED `0x78..0x7F` は選択中パターン＝Green/Magenta、待機＝Blue で常時投影されるため、本体の `Pad 1-8/9-16` ボタンを押した瞬間に現在のパターン位置が見える）。
     - `ModStrip`: `FloorReflection`（床面反射・霧深度）へ連続バインド、`PitchBend`: `ControlSurfaceState::pitch_bend` (`-1.0..=1.0`) による **光のテンション・ベンド**（どのノブの `overridden` フラグも汚さない純粋な一時オフセット：上方向 `+` で天井・アクセント・セル HDR 出力の増光スウェル＋クールホワイト〜氷青への色温度シフト、下方向 `-` でダッキング減光＋ウォームアンバーへの色温度シフト、指を離すと `0.0` で基準光へ無傷復帰）、25 鍵 `KeyOn`: ベロシティとノート位置に応じた空間フラッシュ & アクセント変調。
3. **FFI 共有と macOS アプリ終了クリーンアップ**:
   - `night-ffi` に MiniLab / LPD8 受信バイト投入・16 パッド LED SysEx 差分回収 API を追加し、Swift 側に MIDI デコード状態機械を二重実装しない。
   - `DarkNightAppDelegate`（`macos/Sources/DarkNightMac/main.swift`）の `applicationShouldTerminate(_:)` が `.terminateLater` を返し、`await appState.stopAndWait()`（350ms 上限タイムアウト付きで全 16 パッド消灯フレーム送出 + `await client.close()` + `await fieldLink.stop()`）の完了後に `reply(toApplicationShouldTerminate: true)` を返すことで、終了時の実機消灯と再起動直後の `already_connected` レース根絶を両立させる。
4. **案β＋配置A UI 統合（`ComposeSpatialOverviewBar` [3D Field ライブ投影 ＋ 112灯マトリクス] + `downEdge` `MiniLabStageDockView`）**:
   - `ComposeSpatialOverviewBar` の左側に 16:9 の生 Metal EDR **3D Field ライブ投影ペイン**（`BunkerMetalView(appState:interactiveSculpt:preferredFPS:demandDriven:)`、`demandDriven: true` により `renderRevision` 変化または動的共鳴・減衰・Story/Demo 中のみ 30fps で描画し、完全静止時は FFI 呼び出しも GPU present も `@Published` 更新も 0 回に保つ）を並べ、中央に `night_core::rig::derive_ceiling_overview_srgb_112` の 14×8=112 セル sRGB マトリクス、右側にパターン・カメラ切替と 3D ペイン折りたたみトグルを配置する。
   - `night_engine_fill_minilab_telemetry` が実機からの最新 `pitch_bend`・`mod_wheel`・最終パッドバンク (`0` or `1`)・128-bit `active_notes_bitmap` を `MiniLabConsoleState` へ投影する。画面上の仮想操作（25鍵・`Pitch`・`Mod`）は実機の分割 SysEx 受信バッファやチャンネル設定と干渉しないよう物理 MIDI デコーダ（`MiniLabVm::decode_packet`）を通さず、専用 FFI 経由で正規化イベント層（クッション②: `apply_gear_event_to_surface`）へ直接合流させ、押鍵表示は実機 bitmap と仮想 bitmap の OR で合成する。

## やってはいけない

- **物理 CoreMIDI ポートの直接オープン禁止**: 必ず `snapshot.owns(gear)` かつ `Lnx/dark-night/<lease_token>/` プレフィックスを満たす `nativeInputs` / `nativeOutputs` のみを触る。
- **仮想コンソール操作を合成 MIDI バイト列として `MiniLabVm::decode_packet` に流すことの禁止**: 実機からの分割 SysEx プローブ応答の破棄やカスタムパッド ch 設定との衝突を招くため、仮想操作は必ずクッション②（正規化 `GearControlEvent`）へ合流させる。
- **Encoder 1 / 9 を無条件に Absolute (`val / 127.0`) として扱うことの禁止**: MiniLab mkII の工場出荷 Memory 8 では `CC 112` / `CC 114` が Relative #1 (`61..67`) であるため、モードを無視するとノブが 50% 付近に張り付く。
- **ch10 パッド Note `36..43` と ch1 鍵盤 Note `36..43` のチャンネル無視混同の禁止**: `Oct -2` 時の鍵盤 C1..G1 がパッド誤爆を引き起こすため、必ず MIDI チャンネルを区別する。
- **MiniLab 本体 Flash スロット (`0x01..0x08`) への書き込み SysEx (`06` SAVE 等) の禁止**: ユーザーのプリセットを破壊しないよう Working Memory (`0x00`) の読み取りと揮発 LED 更新のみを行う。
- **SwiftUI における `.offset` 後の `.gesture` / `.contentShape` 配置の禁止**: 25鍵の黒鍵等で `.offset` の後ろに `.gesture` を置くとレイアウト原点側に当たり判定が残るため、当たり判定とアクセシビリティ要素を付与した上で `.padding(.leading, ...)` でレイアウト枠ごと配置する。

## Status log

- 2026-12-28: Active（`mem_1CiTQercLpu5Vex4Qt4WcC`、実機 FW `2.1.1` Working Memory プローブ反映、Lean 4 空公理 17 定理・Quint 42 シナリオ/30 チェック・Santa Dual Review PASS）。
- 2026-12-28: Slice 2（`mem_1CiTW5x8kkWUp2iakRwvLG`、案β 上部 112 灯空間俯瞰ストリップ ＋ `CUEdgeShell.downEdge` Arturia MiniLab mkII コンソールドック・25鍵折りたたみトグル）を統合。
- 2026-12-28: 実機試奏フィードバック反映（`mem_1CiTf3rTgYN4iLy6BPbxYm`、`Pitch` ストリップを元のノブ値を汚さない光のテンション・ベンド［輝度スウェル×色温度シフト］へ刷新し、`Compose` 上部俯瞰ストリップ左側にオンデマンド 30fps 生 Metal EDR の 16:9 3D Field ライブ投影ペイン［配置A］を統合）。
- 2026-12-28: Slice 3 `lnx-gear` 正本昇格と参照統合（`mem_1CiU2EBX8fuNAidHsNn31x`、`chronista-club/lnx` PR #84 `11735b32e6e196ca94d399e80b31cfae88a4eb0f` の `lnx-gear` クレートを `night-core` から参照して `minilab_vm.rs` と `Rgb8` を正本 re-export へ置換し、昇格完了した重複 `formal/` を撤去）。
