# 02. Slang × macOS 生 Metal 地下要塞レンダラ・5色グリッド & 床面反射設計

> **Status**: Active
> **Related**: spec 02 (`docs/spec/02-bunker-metal-renderer.md`), design 01 (`docs/design/01-architecture.md`), `mem_1Che9oC8ta95tX9CjcSgWt`, `mem_1Che9wteBbA793MrGhNT5v`
> **対象**: `clubs/bunker.kdl`, `shaders/bunker_scene.slang`, `shaders/hdr_post.slang`, `crates/night-core/src/`, `crates/night-rhi/src/`, `crates/dark-night/src/`

## Abstract

spec 02 を実現するため、Khronos Slang シェーダから `slangc` で Metal Shading Language (MSL) を生成し、`objc2-metal` / `objc2-quartz-core` による macOS 生 Metal パイプラインで地下要塞 `bunker.kdl` を描画する。
空間描画はフルスクリーンの解析的レイ・ジオメトリ交差＋物理ベース平面エリア反射（天井 14×8 の 5 色グリッド → 磨きコンクリート床・柱・モノリス・ボリューメトリック霧）を `Rgba16Float` HDR バッファに描き、第 2 パスで HDR ブルームとトーンマッピングを行う。

## Architecture

```mermaid
flowchart LR
    KDL["clubs/bunker.kdl<br/>main 2色 + accent 3色"] --> Core["night-core<br/>ControlSurfaceState + BunkerGpuUniforms"]
    Keys["winit Keyboard / CLI<br/>1-4, B, Space, Knobs"] --> Core
    Slang["shaders/*.slang"] -->|"slangc -target metal"| MSL["Generated MSL Source"]
    MSL --> MetalRHI["night-rhi::metal<br/>MTLDevice + MTLRenderPipelineState"]
    Core -->|"256B Aligned Uniform Buffer"| MetalRHI
    MetalRHI --> Pass1["Pass 1: Bunker HDR Scene<br/>(Rgba16Float Offscreen)"]
    Pass1 --> Pass2["Pass 2: HDR Bloom & ToneMap<br/>(CAMetalLayer EDR / Readback PNG)"]
```

## Data Model

### 1. 5色グリッドパレット `GridPaletteSpec` (`crates/night-core/src/blueprint.rs`)
`grid` ノードの拡張構造：
```kdl
grid rows=14 cols=8 gap=0.16 seed=42 accent-ratio=0.10 {
    main "#f4f7ff" "#b8d2ff"
    accent "#ff9f2e" "#2ee6ff" "#ff3b5c"
}
```
- `main_colors: [[f32; 3]; 2]` — メイン 2 色（sRGB → リニア変換済み）。`bunker.kdl` 設定値：`#f4f7ff`（クールホワイト）、`#b8d2ff`（ペールスチールブルー）。
- `accent_colors: [[f32; 3]; 3]` — アクセント 3 色（sRGB → リニア変換済み）。既定：`#ff9f2e`（アンバー）、`#2ee6ff`（シアン）、`#ff3b5c`（クリムゾン）。
- `accent_ratio: f32` — アクセントパネルの基準出現率（既定 `0.10` ＝ 全体の約 10%）。
- `seed: u32` — パネルごとの色割り当てを決める決定論的シード。

### 2. ツマミ役割の洗練 (`crates/night-core/src/surface.rs`)
- `K1 (CeilingIntensity)`: メイン 2 色パネルの HDR 輝度スケール
- `K2 (GridDensity)`: 点灯するグリッド列・セルの開口密度
- `K3 (AccentMix)`: アクセント 3 種の輝度ブーストおよび実効出現率変調（`0.0` でアクセント消灯 → 回すと差し色が浮かび上がる。`P8` 解除時は時定数付きで復帰）
- `K4 (FloorReflection)`: コンクリート床の鏡面反射強度（濡れ感・ラフネス）制御（`P8` 解除時は時定数付きで復帰）
- `K5 (ColorTemperature)`: 全体の色温度シフト（寒色スチール 〜 暖色アンバー）
- `K6 (CameraOrbit)` / `K7 (ResonanceBlend)` / `K8 (MasterDimmer)`: カメラ周回・共鳴感度・マスターディマー

### 3. GPU Uniform バッファ `BunkerGpuUniforms` (`#[repr(C, align(16))]`, 256-byte 固定長)
CPU（Rust）と GPU（Slang `ConstantBuffer<BunkerUniforms>`）でバイト単位で一致する `[f32; 4]` × 16 個 = 256 bytes の構造体：
- `cam_pos_fov: [f32; 4]` (`xyz` = カメラ位置, `w` = `tan(fov_rad * 0.5)`)
- `cam_right_aspect: [f32; 4]` (`xyz` = カメラ Right 基底, `w` = `width / height`)
- `cam_up_time: [f32; 4]` (`xyz` = カメラ Up 基底, `w` = `elapsed_sec`)
- `cam_forward_fog: [f32; 4]` (`xyz` = カメラ Forward 基底, `w` = `fog_density`)
- `grid_dims: [f32; 4]` (`x` = width `18.0`, `y` = ceiling_y `4.6`, `z` = depth `32.0`, `w` = center_z `-2.0`)
- `grid_params: [f32; 4]` (`x` = rows, `y` = cols, `z` = gap, `w` = seed as f32)
- `light_controls: [f32; 4]` (`x` = main_hdr_scale, `y` = accent_hdr_scale, `z` = active_grid_ratio, `w` = effective_accent_ratio)
- `surface_controls: [f32; 4]` (`x` = floor_reflectivity, `y` = floor_roughness, `z` = fog_anisotropy, `w` = backlight_intensity)
- `tint_and_dimmer: [f32; 4]` (`xyz` = kelvin_tint_rgb, `w` = master_dimmer)
- `main_color_0: [f32; 4]`, `main_color_1: [f32; 4]`
- `accent_color_0: [f32; 4]`, `accent_color_1: [f32; 4]`, `accent_color_2: [f32; 4]`
- `monolith_bounds: [f32; 4]` (`x` = half_w, `y` = height, `z` = half_d, `w` = center_z)
- `pillar_and_slit: [f32; 4]` (`x` = pillar_x, `y` = pillar_half_size, `z` = back_wall_z, `w` = slit_y)

## Implementation

### 1. Slang シェーダによる天井 5 色グリッドと床面ラフネス反射 (`shaders/bunker_scene.slang`)
- **パネル評価関数 `evalCeilingGrid(xz)`**:
  - 天井範囲内のセル `(r, c)` と目地マスクを計算し、`pcgHash(r, c, seed)` から `[0, 1)` の乱数値を決定論的に得る。
  - 乱数が `effective_accent_ratio` 未満の少数セルには 3 種の `accent_color` のいずれか × `accent_hdr_scale` を割り当て、残りの大多数セルには 2 種の `main_color` をブレンドして `main_hdr_scale` で発光させる。
  - これにより K1（メイン）を 0 近くまで絞っても K3（アクセント）が開いていれば、少数のアンバー・シアン・クリムゾンのパネルだけが闇の中に浮かぶ。
- **床への天井映り込み**:
  - 床面（`y = 0.0`）上の点 `P` と視線ベクトル `V` に対し、コンクリートの微細プロシージャル法線揺らぎを加えた反射方向 `R = reflect(I, N)` を天井面 `y = ceiling_y` と交差させる。
  - ラフネスに応じた複数オフセットサンプルで `evalCeilingGrid(hit_xz)` を積分し、Schlick フレネル項 `F0 + (1 - F0)(1 - N·V)^5` と `floor_reflectivity` を掛けることで、頭上の 5 色グリッドがそのまま床に鈍く伸びて映り込む。
- **建築要素とボリューメトリック散乱**:
  - 左右のコンクリート列柱、中央奥の黒いモノリス（シルエット）、最奥のホライゾン逆光スリットを交差判定で描き、視線上のレイマーチステップで天井グリッドからの下向きフォグ散乱光を重ねる。

### 2. Slang コンパイルと生 Metal 実行 (`crates/night-rhi/src/slang.rs`, `metal.rs`)
- Slang の `[shader("vertex")]` / `[shader("fragment")]` 属性を付与したモジュールに対し、`slangc <file.slang> -target metal` を呼び出して一括 MSL 文字列を取得し、`MTLDevice::newLibraryWithSource_options_error` で `MTLLibrary` を生成する。
- Pass 1 は `MTLPixelFormat::RGBA16Float` オフスクリーンテクスチャへ HDR 描画し、Pass 2（`hdr_post.slang`）で周囲サンプルによるソフト HDR ブルームと ACES 系トーンマッピングを適用する。
- ウィンドウ描画時は `CAMetalLayer` に `RGBA16Float` + `wantsExtendedDynamicRangeContent = true` を設定して EDR 表示を行い、`--dump-frame` 時は `RGBA8Unorm` リードバックテクスチャへ出力して PNG 保存する。

## やってはいけない

- **CPU と Slang `ConstantBuffer` の間で `vec3`（12-byte/16-byte 境界差）を裸で並べない**: Metal (MSL) の `float3` パディング差異によるレイアウトずれを防ぐため、`BunkerGpuUniforms` の全フィールドは必ず `[f32; 4]`（`float4`）単位に揃える。
- **`slangc` 不在時のエラーメッセージを握り潰さない**: コンパイルエラー時はシェーダパス・終了コード・`stderr` 全文をそのまま返し、即座に原因特定できるようにする。
- **オフスクリーン検証でトーンマップ前の `NaN` 画素を見逃さない**: GPU テストではリードバックしたピクセル群が有限かつ期待する明暗差（通常点灯 ＞ Blackout）を持つことをアサートする。
- **ボリューメトリック・レイマーチで天井グリッドの鋭いエッジを低ステップ無ジッターのまま直接サンプルしない**: 10 ステップ前後で `evalCeilingGrid` を直接引くと空間の霧に階段状の縦バンディングが発生する。Interleaved Gradient Noise でステップ開始位置をジッターし、空気中で拡散した滑らかなオーバーヘッド減衰として積分する。
- **床面に低周波の大きな法線波打ち（プール水面のような歪み）を入れない**: 地下要塞の磨きコンクリート床の説得力は直線的なパースと異方性ラフネス滲みから生まれるため、法線摂動は微細な高周波グレインに留める。

## Status log

- 2026-12-03: M1 初版作成・Apple M5 生 Metal 実描画と視覚調整を反映。
