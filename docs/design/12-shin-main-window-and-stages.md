# 12. シン・Main Window (`SwiftUI + CreoUI`) 設計 — 5 動詞ステージ・構図 X 直交 Node Flow & `night-ffi` EDR 統合

> **Status**: Active
> **Related**: spec 12 (`docs/spec/12-shin-main-window-and-stages.md`), design 11 (`docs/design/11-club-field-resonance.md`), `mem_1CiSKWvEa1ea4Sx1Cjvf34`, `mem_1CiGQPaCAiXNcKth2AEVGE`, `mem_1CiDbnCiW33pxJQW5eHnut`
> **対象**: `crates/night-ffi/src/lib.rs`, `visionos/DarkNightVision/Bridge/night_ffi.h`, `macos/`, `scripts/build-app.sh`

## Abstract

`Ladyland` と視覚言語・操作文法を完全統一するため、macOS アプリ外殻を `SwiftUI + CreoUI (packages/swift)` で構成し、空間計算・Luau パターン評価・GPU バッファ生成の唯一の正本を純粋 Rust の `night-ffi`（`night-core` + `night-script`）に保つ二層アーキテクチャを採用する。`club-field` 同期は Swift `UnisonClient`（`ConnectedSlave`）を Principal として接続し、UI は常に `FieldSSOTSnapshot`（Field 上の確定 slot 投影）を表示する。

## Architecture

```mermaid
flowchart TB
    subgraph MacApp["macos/ (SwiftUI + CreoUI + UnisonClient + LnxClient)"]
        Shell["CUEdgeShell<br/>upEdge: GlobalStageBarView<br/>leftEdge: 5-Verb CURail + L-Peek<br/>rightEdge: Inspector / LPD8 / Log CURail"]
        Compose["1. Compose (1stView · Static Launch)<br/>ComposeFlowLayoutMath + FlowCableRouter<br/>構図 X 直交 Node Flow Canvas"]
        Play["2. Play (Performance Locked)<br/>BunkerMetalView (CAMetalLayer EDR rgba16Float)"]
        Other["3. Mix (8ch Lighting Console)<br/>4. Edit (Pattern & Story + Demo:124BPM)<br/>5. Produce (PNG Capture / EDR Health / Vision UDP)"]
        Field["DarkNightFieldLink (ConnectedSlave)<br/>FieldSSOTSnapshot + ownVisionRevs"]
        Lnx["DarkNightLpd8Link (LnxClient)<br/>AKAI LPD8 mk2 Lease & RGB SysEx"]
    end

    subgraph RustCore["crates/night-ffi (libnight_ffi.a — Pure Rust)"]
        Core["night-core<br/>SpaceBlueprint / ControlSurfaceState<br/>apply_vision_directive / BunkerGpuUniforms"]
        Script["night-script<br/>mlua Luau Sandbox (8 Bundled + Custom Patterns)"]
    end

    subgraph Studio["Local / LAN Studio"]
        FieldD["club-field ([::1]:7879 ~hq via presence.List)<br/>sound.{guitar,bass,drums,kbd}<br/>.pulse / .cue / vision.{camera,light}"]
        LnxD["lnx-server (App Group / Endpoint)"]
    end

    Shell --> Compose
    Shell --> Play
    Shell --> Other
    Field <-->|"Unison QUIC Slave"| FieldD
    Lnx <-->|"LnxClient"| LnxD
    Field <-->|"Resonance & Vision Directives"| Core
    Lnx <-->|"Knobs / Pads / 8xRGB LEDs"| Core
    Core --> Script
    Script -->|"256B Uniforms + 2816B Rig"| Play
```

## Data Model & Pure Calculations

### 1. 5 動詞ステージ状態機械 (`StageShellModel.swift`)
- `WorkspaceStage`: `.compose`（既定 1stView）, `.play`, `.mix`, `.edit`, `.produce`。
- 各ステージごとに `StagePosture { leftPeekOpen: Bool, rightPeekOpen: Bool, rightTab: RightInspectorTab }` を記憶する：
  - `Compose`: `leftPeekOpen = false`, `rightPeekOpen = true`, `rightTab = .inspector`（ノードをクリックすると右インスペクタで即調整できる）。
  - `Play`: `leftPeekOpen = false`, `rightPeekOpen = false`, `isPerformanceLocked = true`（3D バンカーを画面いっぱいに広げ、テキスト入力フォーカス奪取を禁止）。
  - `Mix` / `Edit` / `Produce`: 各シーンの専用目次 L-Peek と連動。
- `downEdge`（`downEdgeSpan: .center`）には spec 13 Slice 2（案β、`docs/design/13-minilab-gear-vm.md`）に基づき **Arturia MiniLab mkII (Black Edition) コンソールドック**（`MiniLabStageDockView`、25鍵のワンクリック折りたたみ ＆ ドック最小化トグル付き）を統合し、`Compose` 中央上部には 16:9 オンデマンド 3D Field ライブ投影ペイン＋112 灯天井リグ空間俯瞰ストリップ（配置A: `ComposeSpatialOverviewBar`）を配置する。

### 2. 構図 X `Compose` 直交 Node Flow (`ComposeFlowLayoutMath.swift` & `FlowCableRouter.swift`)
- すべてのカード原点・寸法は **8pt 格子** 上で純粋関数として導出し、手動ドラッグ自由配置は持たない（同じ状態からは常に同じ美しい図面になる）。
- **3 列 + 2 縦ダクト構成（左 → 右、全ノードに `CreoUI` の `CreoIcon` ベクタアイコンを使用しカラー絵文字は一切使用しない）**:
  - **列 0（`DarkNight` 空間ソースコンテナ 4 基）**:
    1. `Ceiling Grid`（`CreoIcon(.faders)`、天井 112 パネル・5 色 HDR：`Ceiling Intensity`, `Grid Density`, `Accent Mix`, `Color Temp`）
    2. `Floor & Fog`（`CreoIcon(.compass)`、コンクリート床反射・モノリス：`Floor Reflection`, `Master Dimmer`）
    3. `Pattern (Luau)`（`CreoIcon(.code)`、現在選択中の `.luau` パターン名または `Origin Bypass`、`Resonance Blend`）
    4. `Camera Rig`（`CreoIcon(.crosshair)`、4 カット `wide` / `crowd` / `stage` / `orbit` ＋ `Camera Orbit`）
  - **ダクト 0**（6pt レーンピッチ・半径 6pt 円弧ベンド直交配線）：
    - `Ceiling Grid`, `Floor & Fog`, `Pattern` ──▶ `vision.light`
    - `Camera Rig` ──▶ `vision.camera`
  - **列 1（Vision 送出バス 2 基 ＋ ピア流入 `Sound 4 Stems` 4 基）**:
    - 上段：`vision.light`（`CreoIcon(.sparkles)`、Field SSOT 上の `ceiling`, `floor`, `blackout` / `released`, `rev`）、`vision.camera`（`CreoIcon(.eye)`、Field SSOT 上の `rig`, `rev`）
    - 下段：`sound.guitar` (`CreoIcon(.star)`), `sound.bass` (`CreoIcon(.magnet)`), `sound.drums` (`CreoIcon(.record)`), `sound.kbd` (`CreoIcon(.pianoKeys)`)（`Ladyland` が Field に置いた 4 ステムのライブバー・`active`・`voices`・`muted`）
  - **ダクト 1**（6pt 円弧ベンド直交合流）：
    - `vision.light`, `vision.camera`, および `sound.{guitar,bass,drums,kbd}` の全 6 本が整然と右端 `FIELD` へ合流する。
  - **列 2（右端 SSOT 合流：`FIELD` カード、`CreoIcon(.plugsConnected)`）**:
    - 実際に `Join` 中の `~hq`（または `@<owner>~<name>`）＋ 4 段階スコープバッジ（`Loopback` / `LAN` / `Hub Shared` / `Hub Public`）＋ 接続ランプ ＋ `.pulse`（BPM / Playing）＋ 最新 `.cue`（`#seq kind · label`）＋ Quick Cue 送出ボタン群（`Drop / Build / Break / Pulse`）。

### 3. `club-field` 双方向 Slave 同期・`presence.List` 自動追従とエコー抑止 (`DarkNightFieldLink.swift`)
- `UnisonClient` + `ClubFieldProtocol.join`（`FeedAcceptor.register` 先行、optional `join_token` 対応）で `ConnectedSlave` を張る。`--field` も `DARK_NIGHT_FIELD_TARGET` も未指定のときは同一 `presence` チャネル上でまず `List`（`{}`）を呼び、`owner == ""` の手元 Field（例 `~hq`）を自動選択して `Join` し、`config.target` と `onConnectionChanged` を更新して `upEdge`・`Compose`・L-Peek・R-Peek・Produce の表示を即時同期させる（`List` 未対応・空リスト時は `~hq` にフォールバック）。
- **送出**: `DarkNightVisionOutboundPlanner` が `vision.camera`（離散即時）、`vision.light`（連続ノブ 33ms〜50ms コアレス、Blackout / Release は即時）、`.cue`（`seq = max(remoteSeq, localSeq) + 1`, `label: "dark-night"`）の差分だけを compact JSON で `slave.setBytes` する。
- **エコー防止**:
  - `slave.setBytes` が返した確定 `SlotUpdate.rev` を `ownVisionRevs[slot]` に記録し、`slave.changed()` で到着した更新が `ownVisionRevs` に含まれる場合は自己エコーとして消費・無視する（中間 `rev` 畳み込みに備え `r <= update.rev` も掃除）。
  - 外部（`Lnx Create` 等）からの `vision.camera` / `vision.light` は `NightVisionEngine` に適用した直後、`planner.absorbDirective(...)` で該当 slot のみ送出プランナへ吸収し、無駄な送り返し `Set` をゼロにする。
  - 入場時 `snapshot` に既存の `vision.*` があり、ローカルが未 override の slot は Field 側の値を引き継いで該当 slot のみ吸収する。

### 4. `night-ffi` 単眼 Metal EDR 描画 (`crates/night-ffi/src/lib.rs` & `BunkerMetalView.swift`)
- `night-ffi` は引き続き `night-core` と `night-script` のみに依存し、`visionOS` の `-Z build-std` を一切壊さない。
- `night_engine_fill_camera_buffers(engine, aspect, out_uniforms_256, out_rig_2816)` を追加し、現在のアクティブカメラ（`0..3`）とウィンドウアスペクト比で単眼 `BunkerGpuUniforms` を出力する。
- `BunkerMetalView`（`NSViewRepresentable` + `CAMetalLayer`）は `.rgba16Float` / `wantsExtendedDynamicRangeContent = true` / `extendedLinearSRGB` で構成し、同梱 `Contents/Resources/shaders/{bunker_scene,hdr_post}.msl`（開発時はリポジトリ `shaders/*.slang` からの事前/オンデマンド MSL）から 2 パス（Scene HDR → Bloom & EDR ToneMap）を描画する。
- **静止省電力規律**: `Play` および `Edit` はフル 60fps で `BunkerMetalView` を駆動する一方、1stView である `Compose` 上部の小型 3D Field ライブ投影ペインは `demandDriven: true` (`preferredFPS: 30.0`) でマウントし、完全静止待機中は FFI 呼び出し・GPU drawable present・`@Published` 更新を一切行わず（負荷ゼロ）、パラメータ操作時と動的共鳴・減衰・Story/Demo 中のみ最大 30fps で描画する。

## やってはいけないこと

- **起動時に `showcase_32s.kdl` 自動再生や `Demo:124BPM` を勝手に ON にしてはいけない**:
  - 1stView (`Compose`) は必ず静止状態で開くこと（`--autoplay` / `--demo` 明示指定時、またはユーザーが `Edit` / `upEdge` で明示 ON にしたときだけ動かす）。
- **`crates/night-ffi/Cargo.toml` に OS / ネットワーク依存（`tokio`, `club-field`, `objc2` 等）を追加してはいけない**:
  - `night-ffi` は `visionOS` と `macOS` が共有する純粋計算 C ABI 層として保つ。
- **`Compose` Node Flow で斜めベジェ曲線や自由ドラッグ座標を導入してはいけない**:
  - `Ladyland` / `Lnx Create` と同じく 8pt 格子＋半径 6pt 円弧ベンドの決定論的直交ハーネス配線を守る。
- **`vision.light` の `blackout: true` 受信時に `K1` / `K4` ノブ値を `0.0` で潰してはいけない**:
  - 逆写像と Blackout ノブ保護は `night_core::apply_vision_directive`（FFI 経由）に一元化する。

## Status log

- 2026-12-21: 初版 Draft 作成（`mem_1CiDbnCiW33pxJQW5eHnut`）。
- 2026-12-25: シン・Main Window (`CUEdgeShell` 5 動詞ステージ・構図 X 直交 Node Flow・`CreoIcon` ベクタ統一・`presence.List` `~hq` 自動追従) 実装。
- 2026-12-29: `creo-ui` v0.40 追従 & L4 防御強化（`mem_1CiUUHMrLzdykKhENDyDdy` — `Ichimi Bass` を含む 6 ファミリー / 12 テーマ公式名メニュー対応、`ComposeSpatialOverviewBar` カメラリグ切替への `CUPillGroup` 滑走ピル導入、`.pulse` 経過時間 9 時間上限 `MAX_VALID_STORY_ELAPSED_US` による `i64` オーバーフローおよび `f32` シェーダ時間凍結防止［F-17］、`Produce` ステージへの Vision Pro `DNVP v2` ペアリング鍵入力欄追加［F-20］）。
