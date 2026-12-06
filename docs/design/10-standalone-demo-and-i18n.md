# 10. スタンドアロン・デモ演奏モード & 3言語ライブ切替基盤 設計

> **Status**: Active
> **Related**: spec 10 (`docs/spec/10-standalone-demo-and-i18n.md`), `mem_1Chm3Yf63HhnxExdLMEeRK`, `mem_1Chm3m3fva3YZL2Gvz4gGF`
> **対象**: `crates/night-core/src/{lib,demo,locale}.rs`, `crates/night-ffi/src/lib.rs`, `crates/dark-night/src/{lib,bundle_paths,prefs,main}.rs`, `visionos/DarkNightVision/`

## Abstract

`DarkNight` の macOS 版と visionOS 版の双方で「機材・サーバ無しの単体起動直後から空間演奏が成立すること（Guideline 4.2 対応）」と「`en` [Default] / `ja` / `de` の 3言語ライブ切替」を実現するため、共通計算ロジックを `night-core` の純粋モジュール（`demo`, `locale`）へ集約し、I/O（KDL 設定ファイル・ウィンドウ入力・SwiftUI バインディング）を薄い外殻として接続する。

## Architecture

```mermaid
flowchart TB
    subgraph Core["crates/night-core (Pure Data & Calculations)"]
        Demo["demo.rs<br/>evaluate_demo_resonance()<br/>resolve_effective_resonance()"]
        Locale["locale.rs<br/>AppLocale (En / Ja / De)<br/>UserPrefs KDL Codec & HudCopy"]
    end

    subgraph MacApp["macOS (crates/dark-night)"]
        Prefs["prefs.rs<br/>Application Support/DarkNight/preferences.kdl"]
        Input["Mouse Drag/Scroll/RightClick + [D] Demo + [L] Lang"]
        Burst["burst_bridge (Live FloorBurst QUIC)"]
        MacHUD["Localized Window HUD + Metal EDR"]
    end

    subgraph VisionApp["visionOS (night-ffi + DarkNightVision)"]
        FFI["night_ffi C ABI<br/>demo_enabled / set_knob / trigger_flash / release"]
        LangSwift["AppLanguage.swift (UserDefaults 'en' default)"]
        SwiftUI["BunkerControlView<br/>Language Picker + Sculpt Sliders + Story/Patterns"]
    end

    Burst --> Demo
    Demo --> MacHUD
    Locale <--> Prefs
    Input --> MacHUD
    Locale --> MacHUD

    Demo --> FFI
    FFI --> SwiftUI
    LangSwift --> SwiftUI
```

## Data Model & Pure Calculations

### 1. スタンドアロン・デモ共鳴と優先調停 (`crates/night-core/src/demo.rs`)
- `evaluate_demo_resonance(playhead: TimeUs, cycle_pos_sec: f64, cycle_dur_sec: f64) -> ResonanceInput`:
  - `124.0 BPM` のキック減衰包絡・2拍うねり・32秒周期の静寂→覚醒→クライマックス→余韻カーブに加え、16拍（約 `7.74s`）ごとの小節頭で `"drop"` Cue パルスを自動発生させる。
  - 位相計算は長時間稼働での浮動小数点精度劣化を防ぐため、周期ごとに剰余（`rem_euclid`）を取ってから計算する。
- `resolve_effective_resonance(burst_connected: bool, burst_disabled: bool, demo_enabled: bool, live: &ResonanceInput, playhead: TimeUs, cycle_pos_sec: f64, cycle_dur_sec: f64) -> ResonanceInput`:
  - `burst_connected && !burst_disabled` が真なら常に `live.clone()` を返す（本物の `FloorBurst` セッションが始まった瞬間に内蔵デモは自動で道を譲る）。
  - 未接続かつ `demo_enabled` が真なら `evaluate_demo_resonance(...)` を返す。
  - 未接続かつ `!demo_enabled` なら `playhead` のみ進めた無音 `ResonanceInput` を返す。

### 2. 3言語モデルと KDL 設定永続化 (`crates/night-core/src/locale.rs` & `crates/dark-night/src/prefs.rs`)
- `AppLocale`:
  - 列挙値: `En`（`#[default]`、`code = "en"`, `"English"`）、`Ja`（`"ja"`, `"日本語"`）、`De`（`"de"`, `"Deutsch"`）。
  - `Ladyland` の `AppLanguage.text(_ en, _ ja, _ de)` と同じ引数順の `text<'a>(&self, en: &'a str, ja: &'a str, de: &'a str) -> &'a str` を提供する。
  - 国際共通語彙の規律: `Scene`, `Pattern`, `Story`, `Cue`, `MIDI`, `BPM`, `Blackout`, `Flash`, `FloorBurst`, `LPD8` は独語でも無理に翻訳せず、状態語や操作語（`Standby` / `待機` / `Bereit`、`Demo` / `デモ` / `Demo`、`Intensity` / `輝度` / `Intensität`、`Density` / `密度` / `Dichte`、`Floor` / `床反射` / `Boden` 等）のみ自然にローカライズする。
- `UserPrefs`（KDL 正本表現）:
  ```kdl
  preferences {
      language "en"
      standalone-demo #true
  }
  ```
  - 保存先: `$HOME/Library/Application Support/DarkNight/preferences.kdl`（App Sandbox 内外で書き込み可能）。

### 3. マウス／トラックパッド空間造形計算 (`crates/dark-night/src/lib.rs`)
- `cursor_to_ceiling_and_accent(x: f64, y: f64, width: u32, height: u32) -> (f64, f64)`:
  - 左ドラッグ中、水平位置 `x / width` を `AccentMix (K3) ∈ [0.0, 1.0]`、垂直位置 `1.0 - (y / height)`（上が明るく下が暗い直感配置）を `CeilingIntensity (K1) ∈ [0.0, 1.0]` にマッピングする（ゼロ幅や NaN 入力時は安全に `0.5` クランプ）。
- `apply_scroll_sculpt(surface: &mut ControlSurfaceState, dx: f64, dy: f64)`:
  - スクロール垂直成分 `dy` で `GridDensity (K2)`、水平成分 `dx` で `ColorTemperature (K5)` を滑らかに微調整する。
- `next_camera_pad(active_camera_index: usize, camera_count: usize) -> Lpd8Pad`:
  - 右クリックごとに `Camera1 -> Camera2 -> Camera3 -> Camera4 -> Camera1` を巡回する。

### 4. `.app` バンドル起動時の初見体験既定値 (`crates/dark-night/src/bundle_paths.rs`)
- Finder / TestFlight から `DarkNight.app` を起動した場合（CLI フラグ無指定時）、既定の Story を `Contents/Resources/stories/showcase_32s.kdl` とし、自動再生（`autoplay = true`）かつ `standalone_demo = prefs.standalone_demo`（初回 `true`）で立ち上げる。これにより審査官がワンクリックで起動した瞬間から 32 秒ショーケースと 124 BPM 共鳴が展開する。
- 開発用 CLI（`cargo run`）では既存の `stories/bunker_session.kdl`・手動開始既定を維持しつつ、`FloorBurst` 未接続時は `standalone_demo` パルスが空間を支える（`--no-demo` で無効化可）。

## やってはいけない（地雷と制約）

- **OS のシステム言語を見て初回既定を勝手に日本語や独語へ変えてはいけない**:
  - 4兄弟共通仕様（`Ladyland` PR #74 準拠）として、未保存時の初回既定は常に `English` (`en`) とし、ユーザーが切り替えた選択のみを永続化する。
- **App Sandbox 内の `Contents/Resources` に設定ファイルを書き込んではいけない**:
  - `preferences.kdl` は必ず `$HOME/Library/Application Support/DarkNight/preferences.kdl`（またはテスト用一時パス）に保存する。
- **`visionOS` クロスコンパイル対象の `night-ffi` に OS I/O クレートを足してはいけない**:
  - `night-ffi` は引き続き純粋な `night-core` + `night-script` のみをリンクし、永続化（`UserDefaults`）は Swift 側 `AppLanguage.swift` で行う。

## Status log

- 2026-12-07: 初版作成（`mem_1Chm3m3fva3YZL2Gvz4gGF`）。
