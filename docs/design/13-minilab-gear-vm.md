# 13. Arturia MiniLab mkII Gear VM と 2 段クッション設計

> **Status**: Active（Status log 参照）
> **Related**: spec 13, `mem_1CiTQercLpu5Vex4Qt4WcC`
> **対象**: `crates/night-core/src/minilab_vm.rs`, `crates/night-core/src/control_patch.rs`, `crates/night-ffi/src/lib.rs`, `crates/dark-night/src/lnx_bridge.rs`, `macos/Sources/DarkNightMacKit/DarkNightLnxLink.swift`, `macos/Sources/DarkNightMac/main.swift`, `formal/quint/minilab_vm.qnt`, `formal/lean/MiniLabCore.lean`

## Abstract

spec 13 を実装するため、`night-core` 内に将来 `lnx-gear` へそのまま移設可能な I/O ゼロ純粋モジュール **`minilab_vm`（クッション①）** と、機種非依存の **`control_patch`（クッション②）** を設け、Rust CLI と macOS `DarkNight.app`（`CNightFFI` 経由）の双方から単一の検証済み Rust 実装を共有する。

## Architecture

```mermaid
flowchart TD
    HW["Arturia MiniLab mkII / AKAI LPD8 mk2"]
    LNX["lnx-server (nativeMIDI=true / IoFence)"]
    BRIDGE["DarkNightLnxLink.swift & lnx_bridge.rs\n(Lnx/dark-night/<lease_token>/... only)"]
    VM["クッション①: night_core::minilab_vm & lpd8_midi\n(I/O ゼロ純粋 Gear VM — Quint & Lean 4 検証)"]
    PATCH["クッション②: night_core::control_patch\n(GearControlEvent -> SpacePatchOutcome)"]
    ENGINE["NightVisionEngine / BunkerLiveApp\n(ControlSurfaceState + PatternBank + club-field ~hq)"]

    HW <-->|"物理 CoreMIDI 独占"| LNX
    LNX <-->|"仮想ポート受信 + SendMidi SysEx"| BRIDGE
    BRIDGE <-->|"raw MIDI bytes / SysEx frames"| VM
    VM -->|"GearControlEvent"| PATCH
    PATCH -->|"SpacePatchAction"| ENGINE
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

1. **`night_core::minilab_vm`（クッション①）**:
   - `MiniLabLedColor`（8 色 enum）と `quantize_rgb_to_minilab(rgb: Rgb8) -> MiniLabLedColor`（`peak < 24 -> Off`、それ以外は `ch * 5 >= peak * 3` の 3-bit 優勢判定で `DarkNight` の全意味色を 8 色へ無浮動小数点で写像 — `formal/lean/MiniLabCore.lean` と完全同一式）。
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
     - `ModStrip`: `FloorReflection`（床面反射・霧深度）へ連続バインド、`PitchBend`: `CameraOrbit` 一時オフセット + 振り切り時 `Flash`、25 鍵 `KeyOn`: ベロシティとノート位置に応じた空間フラッシュ & アクセント変調。
3. **FFI 共有と macOS アプリ終了クリーンアップ**:
   - `night-ffi` に MiniLab / LPD8 受信バイト投入・16 パッド LED SysEx 差分回収 API を追加し、Swift 側に MIDI デコード状態機械を二重実装しない。
   - `DarkNightAppDelegate`（`macos/Sources/DarkNightMac/main.swift`）の `applicationShouldTerminate(_:)` が `.terminateLater` を返し、`await appState.stopAndWait()`（350ms 上限タイムアウト付きで全 16 パッド消灯フレーム送出 + `await client.close()` + `await fieldLink.stop()`）の完了後に `reply(toApplicationShouldTerminate: true)` を返すことで、終了時の実機消灯と再起動直後の `already_connected` レース根絶を両立させる。

## やってはいけない

- **物理 CoreMIDI ポートの直接オープン禁止**: 必ず `snapshot.owns(gear)` かつ `Lnx/dark-night/<lease_token>/` プレフィックスを満たす `nativeInputs` / `nativeOutputs` のみを触る。
- **Encoder 1 / 9 を無条件に Absolute (`val / 127.0`) として扱うことの禁止**: MiniLab mkII の工場出荷 Memory 8 では `CC 112` / `CC 114` が Relative #1 (`61..67`) であるため、モードを無視するとノブが 50% 付近に張り付く。
- **ch10 パッド Note `36..43` と ch1 鍵盤 Note `36..43` のチャンネル無視混同の禁止**: `Oct -2` 時の鍵盤 C1..G1 がパッド誤爆を引き起こすため、必ず MIDI チャンネルを区別する。
- **MiniLab 本体 Flash スロット (`0x01..0x08`) への書き込み SysEx (`06` SAVE 等) の禁止**: ユーザーのプリセットを破壊しないよう Working Memory (`0x00`) の読み取りと揮発 LED 更新のみを行う。

## Status log

- 2026-12-28: Active（`mem_1CiTQercLpu5Vex4Qt4WcC`、実機 FW `2.1.1` Working Memory プローブ反映、Lean 4 空公理 17 定理・Quint 42 シナリオ/30 チェック・Santa Dual Review PASS）。
