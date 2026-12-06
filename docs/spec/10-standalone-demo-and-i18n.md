# 10. スタンドアロン・デモ演奏モード & 3言語ライブ切替基盤 (`en` / `ja` / `de`)

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 06 (`docs/spec/06-story-and-capture.md`), spec 08 (`docs/spec/08-visionos-immersive-space.md`), spec 09 (`docs/spec/09-app-store-testflight.md`), `mem_1Chm3Yf63HhnxExdLMEeRK`, `mem_1Chm3m3fva3YZL2Gvz4gGF`
> **対象**: `crates/night-core/src/{lib,demo,locale}.rs`, `crates/night-ffi/src/lib.rs`, `crates/dark-night/src/{lib,bundle_paths,prefs,main}.rs`, `visionos/DarkNightVision/`

## Abstract

物理 MIDI コントローラ（`AKAI LPD8 mk2` / `lnx`）や外部 `FloorBurst` サーバが存在しない初見ユーザー・App Store 審査環境（App Review Guideline 4.2）においても、アプリを開いた瞬間にバンカー空間の光とビート共鳴が躍動し、マウス／トラックパッド（macOS）および視線・ピンチ操作（visionOS）だけで空間演奏を体験できる **スタンドアロン・デモ演奏モード** と、`Ladyland` と共通仕様の **3言語ライブ切り替え基盤（`English` [Default: `en`] / `日本語` [`ja`] / `Deutsch` [`de`]）** を提供する。

## Motivation

1. **App Review Guideline 4.2（Minimum Functionality）対策と初見 30 秒体験の確立**:
   - 外部 QUIC サーバや MIDI ハードウェアが未接続の素の Mac / Apple Vision Pro で起動した際、画面が静止したままでは「空間演奏楽器」としての価値が伝わらない。内蔵デモ共鳴パルスと `showcase_32s.kdl` 自動再生、およびマウス／スライダーによる直接空間造形を備えることで、単体起動直後から即興演奏の楽しさを成立させる。
2. **4兄弟共通の多言語基盤（`en` [Default] / `ja` / `de`）**:
   - 世界展開および **The Melbourne Exchange** 登録に向け、初回起動時の既定言語を英語（`en`）としつつ、再起動なしで `English`・`日本語`・`Deutsch` を即座に切り替え、ローカル設定として保持できる共通基盤を整える。

## Scope

### In Scope
- **スタンドアロン・デモ共鳴エンジン (`night-core::demo`)**:
  - `124.0 BPM` のビートキック・グルーヴ・32秒周期のビルド＆ドロップ包絡・周期 `Cue` を決定論的に生成する純粋計算層。
  - `FloorBurst` 実接続中は自動的に実ストリームを優先し、未接続かつデモ有効時のみ内蔵デモ共鳴を供給する調停ロジック。
- **macOS 単体起動オートプレイ ＆ マウス／トラックパッド空間造形 (`dark-night`)**:
  - `.app` バンドル起動時（または `--demo` 指定時）は既定 Story を `showcase_32s.kdl` + 自動再生 ON + デモ共鳴 ON とし、起動直後からバンカーが動き出す。
  - ウィンドウ内の左ドラッグ（水平＝Accent Mix `K3`、垂直＝Ceiling Intensity `K1`）、スクロールホイール（水平＝Color Temp `K5`、垂直＝Grid Density `K2`）、右クリック（Camera `1..4` 巡回）、および `[D]` キー（Demo Pulse ON/OFF）をサポート。
- **3言語ライブ切り替え＆KDL 永続化 (`night-core::locale` + `dark-night::prefs` + `visionOS`)**:
  - `AppLocale`（`En` [Default] / `Ja` / `De`）。音楽・空間演出の国際用語（`Scene`, `Pattern`, `Story`, `Cue`, `MIDI`, `BPM`, `Blackout`, `Flash`, `FloorBurst`, `LPD8`）は独語・日本語でも不自然な直訳を避け現場慣例を維持。
  - macOS: `Application Support/DarkNight/preferences.kdl` への KDL 保存、`--lang en|ja|de` 上書き、`[L]` キーによる無再起動ライブ切替。
  - visionOS: `AppLanguage`（`en` [Default] / `ja` / `de`, `UserDefaults` 保存）ピッカーによる無再起動ライブ切替＋単体演奏スライダー／トリガー群（Demo Pulse、Ceiling Intensity、Accent Mix、Flash、Reset）。

### Out of Scope
- バンカー建築寸法やシェーダ表現の変更（Wave 2 本番で mako と共に実施）
- macOS 独自カスタム GUI パネルのデザイン（Wave 2 本番で実施）

## Requirements

### REQ-W2F-001: スタンドアロン・デモ共鳴とライブ接続自動優先調停
**Acceptance Criteria:**
- [x] `FloorBurst` 未接続かつ `demo_enabled = true` のとき、`evaluate_demo_resonance` が `124.0 BPM` の有限・正規化済み `[0.0, 1.0]` エネルギーと周期 `Cue` を生成する。
- [x] `FloorBurst` 接続中（`burst_connected = true`）は常に実ストリームの `ResonanceInput` がそのまま採用され、切断時に再びデモ共鳴へシームレスに復帰する（`demo_enabled = false` のときは無音待機）。

### REQ-W2F-002: 3言語モデル (`en` / `ja` / `de`) と KDL 設定往復
**Acceptance Criteria:**
- [x] 初回既定言語は `AppLocale::En`（`en`）であり、`En -> Ja -> De -> En` の巡回・コード文字列解析・HUD ローカライズ（国際用語維持）が単体テストを通過する。
- [x] `UserPrefs`（言語・デモ有効フラグ）が KDL 形式で無損失シリアライズ／デシリアライズでき、破損・未知入力時もパニックせず既定値（`En`, `demo = true`）へフォールバックする。

### REQ-W2F-003: マウス空間造形と visionOS 単体演奏 FFI・3言語 UI
**Acceptance Criteria:**
- [x] ビューポート上のドラッグ座標およびスクロール差分を正規化ノブ値へ変換する純粋計算と右クリックカメラ巡回が単体テストを通過する。
- [x] `night-ffi` C ABI（デモ切替・ノブ直接操作・Flash 発火・手動オーバーライド解除）がライフサイクルテストを通過し、`visionOS` ターゲット（3言語ライブ切替 UI 込み）が `xcodebuild` でコンパイル成功する。

## Status log

- 2026-12-07: 初版作成（`mem_1Chm3Yf63HhnxExdLMEeRK` / `mem_1Chm3m3fva3YZL2Gvz4gGF`）。
