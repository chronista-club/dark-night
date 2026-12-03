# 05. night-script (mlua / Luau) スクリプティング・112枚天井マトリクス連動・無停止ホットリロード

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 02 (`docs/spec/02-bunker-metal-renderer.md`), spec 04 (`docs/spec/04-floor-burst-resonance.md`), `mem_1Cheargo4MacqAumj39Hhg`, `mem_1ChebH2D32xdtGPfSmxYMm`
> **対象**: `crates/night-core/src/{rig,uniforms}.rs`, `crates/night-script/`, `shaders/bunker_scene.slang`, `crates/night-rhi/src/metal.rs`, `patterns/*.luau`, `crates/dark-night/src/main.rs`

## Abstract

`DarkNight` 本体を再ビルドすることなく、人間や AI エージェントが `.luau` スクリプトで「LPD8 ノブ・パッドの効き方」「天井 112 枚パネルマトリクスの発光模様と床面への映り込み」「モノリス等の空間オブジェクト挙動」「LPD8 パッドの RGB LED 色」を自由に記述・再生し、ファイル保存と同時に無停止でホットリロードできるスクリプティング基盤 `night-script` を導入する。

## Motivation

1. **ビルド待ちゼロでの空間表現の探求と AI エージェント協業**:
   - Rust コードの再コンパイルなしに `.luau` ファイルを保存するだけで空間の動きが変わることで、リハーサル中の即興変更や AI エージェントによるパターン量産が数秒単位で回る。
   - ランタイムには LLM 学習資産が豊富・型検査可能・JIT 不要で Apple Vision Pro でもそのまま高速動作する **`mlua`（`luau` モード）** を採用する。
2. **描画 FPS を 1 ミリも落とさない固定長配線盤 `SceneRigState`**:
   - 毎フレーム Lua テーブルをヒープ確保するのではなく、Rust 側の固定長構造体 `SceneRigState` を `Scope` UserData ハンドル（`rig`）経由で直接書き換えることで GC 停止を防ぎ、GPU へは `BunkerGpuUniforms`（256B）+ `BunkerRigGpuBuffer`（2,816B、合計 3,072B <= 4KB インライン上限）の転送で完結させる。
3. **Ladyland 流「Pattern 再生 × LPD8 手弾き Partial Override」の融合**:
   - ベースの `.luau` パターンが自動再生されている上から、LPD8 の物理ノブを触ればそのチャンネルだけ手弾きで上書き（Override）でき、`P8`（または `R` キー）で再生中のパターンへ滑らかに復帰できるようにする。

## Scope

### In Scope
- `night-core::rig` & `uniforms`:
  - 固定長配線盤 `SceneRigState`（天井パネル個別配列 `cells[168]`、モノリス 3D オフセット/スケール、汎用 `custom_params[24]`、シーン調光パラメータ、LPD8 8 パッド RGB LED 配列）
  - 手動ノブ Override と `P8` 時定数復帰をスクリプト側から 1 行で使える `blend_knob` 純粋計算ヘルパー
  - `BunkerGpuUniforms`（256B）+ `BunkerRigGpuBuffer`（2,816B）および `shaders/bunker_scene.slang` での個別セル発光・濡れたコンクリート床面への鏡面映り込み・モノリス浮遊移動・空間ヘイズ・`P6` Flash 加算連動
- `night-script`:
  - `mlua` (`luau` + 命令数上限サンドボックス) による `.luau` パターンのロード・コンパイル・毎フレーム `tick(inp, rig)` 実行
  - 構文エラー・実行時エラー・無限ループ発生時にプロセスを落とさず直前の正常スクリプトまたは標準 Rust 評価へフォールバックする安全機構
  - ファイル更新時刻（mtime）監視による `.luau` 保存時の無停止ホットリロード
- 同梱パターン（`patterns/*.luau`）とライブウィンドウ統合:
  - 動きの異なる 4 種の初期パターン（`01_bunker_breathe.luau`, `02_tunnel_chase.luau`, `03_radial_ripple.luau`, `04_spectrum_matrix.luau`）同梱
  - `Tab` / `Shift+Tab` による再生パターンのライブ切り替え、CLI `--patterns-dir` / `--pattern` 指定、HUD への現在パターン名（およびエラー時バッジ）表示

### Out of Scope
- TouchDesigner 型の Node Graph GUI エディタ（`mem_1Cheargo4MacqAumj39Hhg` で当面非対象と裁定）
- `story.kdl` 時系列シーケンス記述・LPD8 操作録音・MP4 動画書き出し（次ステップ）

## Requirements

### REQ-M3A-001: 固定長配線盤 `SceneRigState` と 112 枚天井マトリクス＆床面反射 GPU 連動
**Acceptance Criteria:**
- [x] `SceneRigState` から 16-byte 整列・4KB Metal インライン上限内の `BunkerGpuUniforms`（256B）および `BunkerRigGpuBuffer`（2,816B）を `NaN`/`Inf` 汚染ゼロで導出できる。
- [x] `SceneRigState` の特定天井セル（`row, col`）に発光色・輝度を設定すると、`bunker_scene.slang` による Metal GPU 描画で該当天井パネルおよびコンクリート床面の鏡面反射ピクセルが連動して変化する。

### REQ-M3A-002: `night-script` (`mlua/luau`) 実行・サンドボックス・ホットリロード耐性
**Acceptance Criteria:**
- [x] `.luau` の `tick(inp, rig)` からノブ値・`TimeUs`・`.energy`・`.cue` を読み取り、`inp:blend_knob(...)`・`rig:set_cell(...)`・`rig:set_monolith_offset(...)`・`rig:set_pad_led(...)`・`rig:set_custom(...)` で `SceneRigState` を駆動できる。
- [x] 構文エラー、存在しないメソッド呼び出し、および `while true do end` 等の無限ループを含むスクリプトを読み込んでも命令上限で 5ms 以内に中断し、パニックせずフォールバック描画を継続する。
- [x] ディスク上の `.luau` ファイルを書き換えた際、再ビルドなしで新しい振る舞いへ無停止で切り替わり、書き換え先が構文エラーの場合は直前の正常スクリプトを維持する。

### REQ-M3A-003: 同梱パターンバンク切り替えと Partial Override 共存
**Acceptance Criteria:**
- [x] `patterns/` ディレクトリの同梱 `.luau` パターン群をすべてエラーゼロでロード・評価でき、`next_pattern` / `prev_pattern`（`Tab` / `Shift+Tab`）で再生パターンを循環切り替えできる。
- [x] パターン再生中に LPD8 ノブを回すと `blend_knob` により手動値が優先され、`P8 (ReleaseOverrides)` で再びパターンの自動値へ滑らかに戻る。

### REQ-M3A-004: 実機ライブウィンドウでのパターン再生・編集ホットリロード確認
**Acceptance Criteria:**
- [x] `cargo run --release -p dark-night` 起動中、`Tab` で天井 112 枚マトリクスの動きパターンが切り替わり、`.luau` ファイルを編集保存するとビルドなしで即座に画面と LPD8 RGB LED に反映される（実機確認完了 `mem_1ChebH2D32xdtGPfSmxYMm`）。

## Status log

- 2026-12-03: 初版作成・実機パターン再生＆ホットリロード確認完了（`mem_1Cheargo4MacqAumj39Hhg`, `mem_1ChebH2D32xdtGPfSmxYMm`）。
