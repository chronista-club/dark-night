# 12. シン・Main Window (`SwiftUI + CreoUI`) — 5 動詞ステージ・静止起動 `Compose` 直交 Node Flow & `club-field` Principal 同期

> **Status**: Active（Mac 実機目視確認済み）
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 10 (`docs/spec/10-standalone-demo-and-i18n.md`), spec 11 (`docs/spec/11-club-field-resonance.md`), design 12 (`docs/design/12-shin-main-window-and-stages.md`), `mem_1CiSKWvEa1ea4Sx1Cjvf34`, `mem_1CiGQPaCAiXNcKth2AEVGE`, `mem_1CiDbnCiW33pxJQW5eHnut`, `mem_1CiCXmYmkiPEX9Fz33J2Vw`, `mem_1CiFBbbFivLb24khkpd4qF`
> **対象**: `crates/night-ffi/`, `macos/`, `scripts/build-app.sh`

## Abstract

`DarkNight.app`（macOS 版）のメインウィンドウを、従来のフルスクリーン自動再生 3D ウィンドウから、`Ladyland` と共通の `SwiftUI + CreoUI`（`CUEdgeShell` / `CURail` / 6 ファミリー・12 `CreoTheme` / 3 言語 `en`・`ja`・`de`）による **5 動詞ステージ構成（`Compose` / `Play` / `Mix` / `Edit` / `Produce`）** へ刷新する。
起動時は **1stView = `Compose`** が **静止状態**（Story 自動再生 OFF・`Demo:124BPM` 既定 OFF）で立ち上がり、Principal 接続である **`club-field`（既定 `[::1]:7879`、`presence.List` により手元 `~hq` 等へ自動追従）** への `ConnectedSlave` 双方向 SSOT 同期を通じて、独立した空間演奏楽器としての構図 X 直交 Node Flow を Center 中央に提示する。

## Motivation

1. **起動直後の「静かな楽器の佇まい」の確立**:
   - 起動した瞬間に `showcase_32s.kdl` と擬似 124 BPM パルスが勝手に走り出す従来の挙動を改め、1stView（`Compose`）では静止した配線と `~hq` のライブ状態が静かに見える状態で演者を迎える。
2. **`Ladyland` と同型の 5 動詞ステージによる認知コストゼロの往復**:
   - 音の楽器（`Ladyland`）と空間演奏の楽器（`DarkNight`: Field Synthesizer — Spatial Performance Instrument）で演者の制作・実演フェーズは同型であるため、左 `CURail` の 5 動詞（`Compose → Play → Mix → Edit → Produce`）および VP 方式のステージ専用目次 `L-Peek`・演奏ロック規律を `Ladyland` と統一する。
3. **外部拡張性を備えた「構図 X」直交 Node Flow と `club-field` Principal 同期**:
   - `DarkNight` を音の従属ビジュアライザにせず、左列に `DarkNight` 自身の空間ソース群（`Ceiling Grid` / `Floor & Fog` / `Pattern` / `Camera Rig`）、右端に `FIELD ~hq`（そこへ `Ladyland` の `Sound 4 Stems` 等の外部ピアが対等に合流する構図 X）を据えることで、将来の新規空間リグ追加や異種ピア合流を破綻なく受け止める。

## Scope

### In Scope (Step 1)
- **macOS `SwiftUI + CreoUI` アプリ基盤 (`macos/`) と `night-ffi` 拡張**:
  - `CUEdgeShell`（`upEdge` グローバルステージバー、左 `CURail` 5 動詞 + L-Peek、右 `CURail` インスペクタ `Inspector / LPD8 / Log`）。
  - Rust `night-ffi` C ABI を拡張し、macOS 単眼カメラの `BunkerGpuUniforms` (256B) / `BunkerRigGpuBuffer` (2816B) 生成、カメラ切替、Blackout、`club-field` 共鳴・`vision.light` 逆写像、LPD8 パッド RGB 導出を `night-core` / `night-script` の単一正本で駆動。
- **静止起動 & `club-field` (`presence.List` 自動追従 `~hq`) Principal `ConnectedSlave` 双方向同期**:
  - 起動既定は `Compose`・`autoplay = false`・`demo = false`。
  - `UnisonClient` (`ConnectedSlave`) による `[::1]:7879` 上の `presence.List` 自動検出（手元 `~hq` 等へ自動入場、`List` 未対応時のみ `~hq` フォールバック、および `@<owner>~<name>`・4段階スコープ `Loopback / LAN / Hub Shared / Hub Public`・optional `join_token`）への自動参加・5秒静音再試行・`FieldSSOTSnapshot` 純粋投影・確定 `rev` 追跡によるエコーループゼロの `vision.{camera,light}` 双方向同期・単調増加 `.cue` `seq`。
- **5 動詞ステージ画面**:
  - **`Compose`（1stView）**: Center 中央まるごと **構図 X の直交 Node Flow キャンバス**（8pt 格子・6pt 円弧ベンド直交ハーネス配線、ノード選択で右インスペクタ連動、Quick Cue 送出）。
  - **`Play`**: 生 Metal 2 パス EDR（`CAMetalLayer` `.rgba16Float`）バンカー 3D 演奏ビューポート（破壊的編集ロック ON・右 Peek 既定畳み・マウス空間造形・キーボード・`lnx` LPD8 双方向対応）。
  - **`Mix`**: 8ch 調光フェーダー／ノブ卓（`K1..K8` ＋ Override 表示＆一括 Release ＋ 4 ステム入力レベル表示）。
  - **`Edit`**: `patterns/*.luau`（`01..08` + Bypass）＆ `showcase_32s.kdl` Story 試運転デッキ（`Demo:124BPM` テスト信号トグル＋コンパクト 3D プレビュー）。
  - **`Produce`**: PNG スチル書き出し、EDR ヘッドルーム＆Field 同期健全性サマリ、Apple Vision Pro (`DNVP`) 送出トグル。
- **既存 CLI・visionOS 互換**:
  - `crates/dark-night` CLI（`--check` / `--dump-frame` / `--record`）および `visionos/` ビルドを無傷で維持しつつ、`scripts/build-app.sh` で新 `DarkNight.app`（`--check` スモーク対応込み）をビルド・署名・配置する。

### Out of Scope (Non-goal)
- DMX 等の新規外部照明プロトコル追加
（※ 初版で分離していた `Compose` 上部 112 灯空間俯瞰ストリップおよび `downEdge` ハードウェアコンソールドックは spec 13 Slice 2 [`mem_1CiTW5x8kkWUp2iakRwvLG`] の案βとして統合済み）

## Requirements

### REQ-WIN-001: 静止起動と 5 動詞ステージ状態機械 (`StageShellState`)
**Acceptance Criteria:**
- [x] 初回および通常起動時の初期ステージは `Compose` であり、`isStoryPlaying == false` かつ `isDemoEnabled == false` の静止状態で起動する（`Compose` の 3D 投影ペインもオンデマンド駆動のため静止待機中は連続 GPU 描画を行わない）。
- [x] 左 `CURail` の 5 動詞（`Compose / Play / Mix / Edit / Produce`）遷移はステージごとの空間姿勢（`leftPeekOpen`, `rightPeekOpen`, `rightTab`）を保持・復元し、現ステージ再押下で L-Peek を開閉トグル、別ステージ押下で移動先 L-Peek を開く（`Play` の既定は `isPerformanceLocked == true`, `rightPeekOpen == false`）。

### REQ-WIN-002: 構図 X `Compose` 直交 Node Flow レイアウトと 6pt 円弧ベンド配線
**Acceptance Criteria:**
- [x] `ComposeFlowLayoutMath` が左列 4 空間ソース（`Ceiling Grid`, `Floor & Fog`, `Pattern`, `Camera Rig`）→ 中列（`vision.light`, `vision.camera` ＋ `Sound 4 Stems` ピアカード群）→ 右列（`FIELD` SSOT カード）の矩形とポートを 8pt 格子上で決定論的に導出する。
- [x] `FlowCableRouter` が全ケーブルを水平・半径 6pt 円弧ベンド・垂直線分のみの直交ハーネスで配線し、同一ダクト内の重なり区間に 6pt 以上の独立縦レーンを割り当てる（斜め線ゼロ）。

### REQ-WIN-003: `club-field` Principal `ConnectedSlave`（`~` アドレス・`presence.List` 自動追従）と `FieldSSOTSnapshot` 双方向同期
**Acceptance Criteria:**
- [x] `~<name>` / `@<owner>~<name>`（全角 `〜`/`～` 正規化、`#` は Room 記号として案内拒否）の正規アドレス解析と 4 段階スコープ（`loopback` / `lan` / `hub_shared` / `hub_public`）分類、ターゲット未指定時の `presence.List` 手元 Field 自動選択（`owner == ""` 最優先 → `fields[0]` → `~hq` フォールバック）・optional `join_token` 解決、および UI 各所（`upEdge`・`Compose` `FIELD` カード・L-Peek・R-Peek・Produce）への動的反映、ならびに `remoteSlots` から 4 パートステム・`.pulse`・`vision.{camera,light}`・`.cue` を抽出する `FieldSSOTSnapshot` が単体テストを通過する。
- [x] 自身の `setBytes` が確定した `(slot, rev)` を記録することで自己エコーを無視し、外部（`Lnx Create` 等）からの `vision.camera` / `vision.light` 更新のみを `NightVisionEngine` へ反映してエコーループを起こさない（Blackout ON 時の `K1`/`K4` ノブ値保護、および `.cue` の `seq = max(remote, local) + 1` 単調増加を含む）。

### REQ-WIN-004: `night-ffi` 単眼 Metal EDR ブリッジと `.app` パッケージング
**Acceptance Criteria:**
- [x] `night-ffi` が単眼カメラの `BunkerGpuUniforms` (256B) / `BunkerRigGpuBuffer` (2816B) 導出・カメラ切替・Blackout・外部共鳴注入・`vision.light` 適用を C ABI で公開し、Rust 単体テストおよび `visionOS` クロスコンパイルを通過する。
- [x] `scripts/build-app.sh` が `DarkNight.app` を署名付きで生成し、`DarkNight.app/Contents/MacOS/dark-night --check` が正常終了する。
- [x] 実機ウィンドウでの `Compose` 静止起動・5 動詞遷移・`~hq` 同期の目視確認。

### REQ-WIN-005: カラー絵文字ゼロと `CreoUI` (`CreoIcon` / `CreoIconName`) モノクロベクタアイコン統一
**Acceptance Criteria:**
- [x] 左右 `CURail`・`upEdge` グローバルステージバー・`Compose` 直交 Node Flow 全 11 カード・L-Peek / R-Peek インスペクタのアイコンがすべて `CreoUI` の `CreoIcon` (`CreoIconName`) ベクタシェイプ（`.foregroundStyle(...)` によるテーマ／パート色ティント付き）で描画され、アイコン単独コントロールに多言語 `.accessibilityLabel` が付与されている。
- [x] `macos/Sources/` 配下の全 `.swift` ファイルにカラー絵文字（`isEmojiPresentation`・`VS16` `U+FE0F`・`Keycap` `U+20E3`・`U+1F000` 以上の SMP 絵文字）が 1 文字も含まれないことが単体テストで機械検証される。

## Status log

- 2026-12-21: 初版 Draft 作成（`mem_1CiDbnCiW33pxJQW5eHnut`）。
- 2026-12-22: `REQ-WIN-005`（カラー絵文字廃止・`CreoIcon` ベクタアイコン統一）を追加（`mem_1CiFBbbFivLb24khkpd4qF`）。
- 2026-12-22: `REQ-WIN-003` に `presence.List` 自動追従（`#hq` 自動検出・UI 動的更新）を追記（`mem_1CiGQPaCAiXNcKth2AEVGE`）。
- 2026-12-27: Field アドレス記号を `~<name>` / `@<owner>~<name>`（`~hq`）へ改め、optional `join_token` と Room 記号 `#` 案内に対応（`mem_1CiSKWvEa1ea4Sx1Cjvf34`）。
- 2026-12-28: 案βとして `Compose` 上部 112 灯空間俯瞰ストリップと `CUEdgeShell.downEdge` の Arturia MiniLab mkII コンソールドックを統合（spec 13 Slice 2, `mem_1CiTW5x8kkWUp2iakRwvLG`）。
