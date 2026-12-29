# 05. night-script (mlua / Luau) × SceneRigState ゼロ確保配線とホットリロード設計

> **Status**: Active
> **Related**: spec 05 (`docs/spec/05-luau-script-patterns.md`), `mem_1Cheargo4MacqAumj39Hhg`, `mem_1ChebH2D32xdtGPfSmxYMm`
> **対象**: `crates/night-core/src/{rig,uniforms}.rs`, `crates/night-script/src/lib.rs`, `shaders/bunker_scene.slang`, `crates/night-rhi/src/metal.rs`, `patterns/*.luau`

## Abstract

GPU パイプライン（`night-rhi`）や通信プロトコル（`lnx` / `floor-burst`）にスクリプト言語の存在を一切漏らさないため、中間に固定長メモリ **`SceneRigState`** を配置し、新クレート **`night-script`**（`mlua` `luau` モード）が毎フレーム `lua.scope(...)` の非所有 UserData 経由で `SceneRigState` をインプレース更新するアーキテクチャをとる。

## Architecture

```mermaid
flowchart LR
    Surface["ControlSurfaceState<br/>(LPD8 8 Knobs / 8 Pads)"] --> Script["night-script<br/>Luau VM (Sandboxed)"]
    Resonance["ResonanceInput<br/>(TimeUs / .energy / .pulse / .cue)"] --> Script
    Watcher["PatternBank Hot-Reload<br/>(patterns/*.luau mtime)"] --> Script
    Script -->|"Scope UserData: rig:set_*<br/>(0 heap alloc / frame)"| Rig["SceneRigState<br/>(night-core Pure Struct)"]
    Rig -->|"256B + 2,816B Inline Uniforms"| Metal["MetalBunkerRenderer<br/>+ bunker_scene.slang"]
    Rig -->|"pad_leds: [Rgb8; 8]"| Lnx["lnx_bridge<br/>(LPD8 RGB LEDs)"]
```

## Data Model & Interface

### 1. 固定長配線盤 `SceneRigState` (`crates/night-core/src/rig.rs`)
- `MAX_GRID_CELLS = 168`（`14 × 8 = 112` 枚を余裕で収容し、将来 `14 × 12` 等にも対応）
- `CUSTOM_PARAM_COUNT = 24`（`float4 × 6` 分のシェーダ自由パラメータ枠）
- 主なフィールド：
  - `main_hdr_scale: Option<f32>`, `accent_hdr_scale: Option<f32>`, `active_grid_ratio: Option<f32>`, `effective_accent_ratio: Option<f32>`
  - `floor_reflectivity: Option<f32>`, `floor_roughness: Option<f32>`, `fog_density: Option<f32>`, `backlight_intensity: Option<f32>`, `kelvin: Option<f64>`
  - `monolith_offset: [f32; 3]`, `monolith_scale_y: f32`（モノリスのリアルタイム浮遊・スライド・伸縮）
  - `cell_mode_mix: f32`, `cells: [[f32; 4]; 168]`（`xyz` = リニア RGB HDR 発光色、`w` = セル上書きブレンド率 `0.0..=1.0`）
  - `custom_params: [f32; 24]`
  - `pad_leds: [Rgb8; 8]`（スクリプトから上書き可能、未指定時は標準 `derive_logical_pad_colors`）
- **起動手順**:
  1. 毎フレーム最初に `SceneRigState::from_baseline(&blueprint, &surface, &resonance)` で標準 Rust 評価値で初期化する。
  2. アクティブな `.luau` パターンがあれば `tick(inp, rig)` を呼び出し、変更したいセル・ライト・オブジェクト・LED だけを上書きする。
  3. 万一 `.luau` がエラーや命令上限超過を起こした場合は 1 のベースライン（または直前の正常スクリプト）でそのまま描画が続く。

### 2. GPU 定数バッファ（`256B [[buffer(0)]]` + `2,816B [[buffer(1)]]`）
既存の `BunkerGpuUniforms`（`256 bytes`、`[[buffer(0)]]`）の互換性を保ったまま、スクリプト・マトリクス拡張用の **`BunkerRigGpuBuffer`**（`2,816 bytes` = `176 × float4`、Metal の `4,096 bytes` インライン上限内、`[[buffer(1)]]`）を並列バインドする：
- `[0]`: `rig_meta` — `xy`: モノリス XY オフセット、`z`: セル発光による追加天井平均光量（霧・壁面環境光へ反映）、`w`: グローバルセル上書きベース減衰（`0.0..=1.0`）
- `[1]`: `monolith_extra` — `x`: モノリス Z オフセット、`y`: モノリス高さ倍率（`1.0` 基準）
- `[2..8]`: `custom_params[0..6]`（`float4 × 6` = 24 floats）
- `[8..176]`: `grid_cells[168]`（`row * cols + col` インデックス、`xyz` = リニア RGB HDR、`w` = セルブレンド率）

### 3. Luau ホスト API (`crates/night-script/src/lib.rs`)
- **サンドボックス**:
  - `Lua::new()` ＋ `lua.set_memory_limit(16 * 1024 * 1024)`（16 MiB ヒープ上限で単発巨大アロケーション OOM を遮断）＋ `require` (`FsRequirer`) / `loadstring` / `collectgarbage` の明示 `nil` 除去 ＋ `lua.sandbox(true)`
  - `mlua::chunk::ChunkMode::Text`（`"t"` モード、`luaL_isbytecode` による Luau v1..v14 バイトコードヘッダ `0x00..=0x0E` 拒否）に加えて先頭制御バイト（`< 0x09`）および NUL バイト検査を二重適用し、`=` プレフィックス付きチャンク名で純粋テキストスクリプトのみをコンパイル・評価する（未検証バイナリチャンクが `luau_load` に到達することを完全に防ぐ）。また `PatternBank` のディレクトリ走査・ホットリロードでは `symlink_metadata` によりシンボリックリンク追従を禁止する。
  - 1 回の `tick` / ロードあたり最大割り込みチェック回数（`MAX_INTERRUPT_POLLS = 50_000`）を `set_interrupt` で強制し、無限ループを `< 2ms` で安全に打ち切る。
- **`inp`（読み取り専用コンテキスト UserData）**:
  - `inp.time`, `inp.rows`, `inp.cols`, `inp.energy_rms`, `inp.energy_peak`, `inp.bpm`, `inp.has_bpm`, `inp.cue`, `inp.cue_age`, `inp.flash`, `inp.blackout`, `inp.camera`
  - `inp:knob(idx_1_to_8)`（`0.0..=1.0`）、`inp:knob_overridden(idx_1_to_8)`
  - `inp:blend_knob(idx_1_to_8, auto_val, manual_min, manual_max)`：ノブ未操作時は `auto_val`、手動操作中は `[manual_min, manual_max]` マップ値、`P8` 解除時は `0.35s` 指数補間で `auto_val` へ滑らかに戻す！
- **`rig`（書き込み専用 `Scope` UserData — ヒープ確保ゼロ）**:
  - `rig:set_cell_mode(mix)`, `rig:clear_cells(r, g, b, mix)`
  - `rig:set_cell(row, col, r, g, b, mix)`（`row: 1..=rows`, `col: 1..=cols`）
  - `rig:set_main_light(scale)`, `rig:set_accent_light(scale)`, `rig:set_grid_density(ratio)`, `rig:set_accent_ratio(ratio)`
  - `rig:set_floor_reflection(refl)`, `rig:set_floor_roughness(rough)`, `rig:set_fog(density)`, `rig:set_backlight(inten)`, `rig:set_kelvin(k)`
  - `rig:set_monolith_offset(dx, dy, dz)`, `rig:set_monolith_scale_y(scale_y)`
  - `rig:set_custom(idx_1_to_24, val)`
  - `rig:set_pad_led(pad_1_to_8, r_u8, g_u8, b_u8)`

## やってはいけない

- **毎フレーム `Lua::new()` を作り直したり巨大なネスト Table を返させたりしない**: パターン切替・ファイル更新時のみチャンクをコンパイルし、フレームごとの `tick` は事前コンパイル済み `Function` と `lua.scope` のスタック参照 UserData で回す。
- **`set_interrupt` の命令カウンタをリセットし忘れない**: 毎フレーム `tick` 呼び出し前に必ず命令カウンタを `0` に戻さないと、数フレーム後に正常なスクリプトまでタイムアウト扱いになる。
- **Metal `setFragmentBytes` に 4,096 bytes を超える構造体を渡さない**: `size_of::<BunkerGpuUniforms>() == 256` および `size_of::<BunkerRigGpuBuffer>() == 2816 <= 4096` をコンパイル時 `assert!` で保証する。
- **パターン再生中に `P6 (Flash)` やスクリプトの `pad_leds` をベースライン値で潰さない**: `to_gpu_buffers` では `last_flash_at` によるモメンタリ閃光を加算合成し、入力イベント時の LED 同期も常に `pattern_bank.evaluate_frame(...)` を通した `rig.pad_leds` を送る。
- **ホットリロード失敗時に画面を暗転・クラッシュさせない**: 保存途中の半端なファイルや構文エラーを検知した際は、エラーメッセージを保持しつつ直前の正常コンパイル済み関数をそのまま動かし続ける。

## Status log

- 2026-12-03: 初版作成（`mlua` Luau サンドボックス × `SceneRigState` 3,072B Uniform × 無停止ホットリロード設計）。
- 2026-12-29: L4 防御監査反映（`mem_1CiUUHMrLzdykKhENDyDdy`, F-18 & F-26 — 16 MiB VM メモリ上限、`require` / `loadstring` / `collectgarbage` 除去、バイナリバイトコードおよび `patterns_dir` 内 symlink 拒否を追加）。
