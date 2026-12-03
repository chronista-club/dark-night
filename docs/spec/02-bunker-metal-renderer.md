# 02. Bunker Metal Renderer — 5色HDR天井グリッド・床面反射と macOS 生 Metal 描画

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), `mem_1Che9oC8ta95tX9CjcSgWt`, `mem_1Che9wteBbA793MrGhNT5v`
> **対象**: `clubs/bunker.kdl`, `shaders/`, `crates/night-core`, `crates/night-rhi`, `crates/dark-night`

## Abstract

原風景である地下要塞 `clubs/bunker.kdl` を、Khronos Slang シェーダと macOS 生 Metal（`Rgba16Float` HDR / EDR 対応）によって実ウィンドウおよびオフスクリーン検証フレームへ描き切る M1 仕様を定める。
天井発光グリッドは **「基本メイン 2 色 ＋ アクセントカラー 3 種（少なめ）」** で構成し、その光と色彩が暗いコンクリート床へ物理的に映り込むとともに、各要素をツマミ（ノブ／キー入力）で個別に演奏可能にする。

## Motivation

1. **単色ベタ塗りではない、建築的リアリティと色気のある発光グリッド**:
   - 天井一面の白いグリッドの中に微妙な 2 トーンのメイン色と、ごく少数の 3 色アクセントパネルを混ぜることで、無機質な地下要塞に緊張感と奥行きを生む。
   - さらにメイン光量を絞った際に少数のアクセントパネルだけが闇と濡れた床面に浮かび上がるなど、ツマミ操作による豊かな表情変化を実現する。
2. **天井と床の空間的呼応（床への映り込み）**:
   - 天井グリッドの配色・点灯状態・輝度変化がそのまま床のコンクリート面に鈍く伸びて映り込むことで、空間の一体感とスケール感を確立する。
3. **自前 RHI + Slang パイプラインの実機貫通**:
   - M0 で定めた Pure Rust 骨格の上に実際の Slang → MSL コンパイルと Apple Silicon 生 Metal 実行を通し、ウィンドウ試奏と自動 GPU 検証（PNG ダンプ）の双方を確立する。

## Scope

### In Scope
- `clubs/bunker.kdl` の `grid` パレット拡張（`main` 2 色 + `accent` 3 色 + `accent_ratio` + `seed`）と `#rrggbb` リニア色変換
- ツマミ割り当ての演奏特化調整（K1: メイングリッド輝度、K2: 点灯密度、K3: アクセント輝度・比率、K4: 床面反射率・霧濃度、K5: 色温度、K6: カメラ周回、K7: 共鳴感度、K8: マスターディマー）
- 16-byte アライメント整合の GPU Uniform 構造体 `BunkerGpuUniforms` の純粋導出
- Khronos Slang シェーダ（`shaders/bunker_scene.slang`, `shaders/hdr_post.slang`）と `slangc -target metal` コンパイルブリッジ
- `night-rhi` の macOS 生 Metal ランタイム（オフスクリーン `Rgba16Float` HDR シーン描画 → HDR ブルーム・トーンマップパス）
- `dark-night` の Pure Rust `winit` + `CAMetalLayer`（EDR 有効）リアルタイム試奏ウィンドウと `--dump-frame <path.png>` オフスクリーン PNG 書き出し

### Out of Scope
- `lnx-client` による物理 LPD8 mk2 実機 MIDI 通信および `floor-burst` QUIC ネットワーク通信（M2）
- Apple Vision Pro `CompositorServices` / Meta Quest `OpenXR` + Vulkan バックエンド（M3）

## Requirements

### REQ-M1-001: メイン 2 色＋少なめアクセント 3 種の天井グリッド KDL 定義
**Acceptance Criteria:**
- [x] `bunker.kdl` の `grid` ノードで `main` 2 色・`accent` 3 色・アクセント出現比率（既定 `0.10` 前後）・決定論的 `seed` をパースでき、未指定時は既定の 5 色パレットへ安全にフォールバックする。
- [x] 16 進カラー文字列（`#rrggbb`）を sRGB からリニア RGB（`[f32; 3]`）へ正確に変換できる。

### REQ-M1-002: 天井グリッド・アクセント・床反射のツマミ個別コントロールと GPU Uniform 導出
**Acceptance Criteria:**
- [x] K1（メイン光量）・K2（点灯密度）・K3（アクセント光量・出現率）・K4（床面反射・霧）・P5（Blackout）・P6（Flash）およびカメラ選択（P1〜P4）から、非有限値を含まない `BunkerGpuUniforms` を導出できる。
- [x] メイン光量（K1）を絞った状態でもアクセント（K3）を上げればアクセントパネル群と床面への色映り込みを維持できる独立制御が成立する。

### REQ-M1-003: Slang シェーダによる地下要塞・5色グリッド・床面鏡面反射・HDR ポスト処理
**Acceptance Criteria:**
- [x] `shaders/bunker_scene.slang` と `shaders/hdr_post.slang` が `slangc -target metal` でエラーなく MSL へコンパイルされる。
- [x] 床シェーダが視線反射ベクトルと天井グリッド平面の交差（ラフネス滲み＋フレネル減衰付き）を評価し、天井の点灯状態・色変化が床面ピクセルの輝度・色へ反映される。

### REQ-M1-004: macOS 生 Metal RHI パイプラインと実 GPU オフスクリーン検証
**Acceptance Criteria:**
- [x] macOS `MTLDevice` 上で Slang 生成 MSL からパイプラインを構築し、`Rgba16Float` HDR オフスクリーンパスとポスト処理パスを実行して PNG 画像（`--dump-frame`）を出力できる。
- [x] 実 GPU テストにおいて、通常点灯フレームでは天井領域・床反射領域ともに有意な輝度を持ち、`Blackout` 時には画面全体が漆黒へ落ちることが検証される。

### REQ-M1-005: Pure Rust `winit` + EDR `CAMetalLayer` ライブ試奏ウィンドウ
**Acceptance Criteria:**
- [ ] `cargo run -p dark-night` で macOS ウィンドウ（`CAMetalLayer` EDR 有効）が起動し、キーボード入力でカメラカット（`1`〜`4`）・Blackout（`B`）・Flash（`Space`）・メイン輝度・密度・アクセント・床反射をリアルタイムに操作できる（実装・キー単体検証済み、実機ウィンドウ目視確認待ち）。

## Status log

- 2026-12-03: M1 初版 Draft 作成（`mem_1Che9oC8ta95tX9CjcSgWt` に基づく 5色グリッド・床面反射・生 Metal 描画仕様）。
