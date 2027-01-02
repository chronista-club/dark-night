# 01. DarkNight — Field Synthesizer — Spatial Performance Instrument のコア構想とアーキテクチャ境界

> **Status**: Active
> **Related**: `mem_1CideU52a2ENKrXMD23Y8D`, `mem_1Chc3HsctsjmX6XCEP4om1`, `mem_1Chc2LeUbgKnpuJuTPTF3C`, `mem_1ChcmMvzK86bmebbmYkUvZ`, `mem_1ChcmjBajKJAQLnnTaUdYB`
> **対象**: `clubs/bunker.kdl`, `crates/night-core`, `crates/night-rhi`, `crates/night-graph`, `crates/dark-night`

## Abstract

`DarkNight`（`dark-night`）は **Field Synthesizer — Spatial Performance Instrument**（フィールド・シンセサイザー ―― 空間演奏の楽器）である。`club-field`（`~hq`）や `floor-burst` の場（Field / Club）において、生音と気配（`sound.*` / `.energy` / `.pulse` / `.cue`）を感じ取りながら、光・闇・建築空間・カメラ・シェーダをライブに実演する。
表現の自由度と将来の拡張性に一切の天井を作らないため、WebGPU 最大公約数のラッパーに依存せず、**Pure Rust の Render Graph + 薄い自前 RHI（生 Metal / 生 Vulkan / 将来 WebGPU）× Khronos Slang シェーダ**を中核に据える。

## Motivation

1. **音の楽器と空間の楽器の分離による「バンドセッションの喜び」**:
   - `ladyland` は音とグルーヴに 100% 集中し、`dark-night` は光・闇・空間・カメラの即興演奏に 100% 集中する。
   - 固定 BPM の機械的支配ではなく、実時間 `TimeUs` の上で熱量（`.energy`）とアイコンタクト（`.cue`）によって人間・AI が呼吸を合わせ、二度と同じ夜にならない空間を立ち上げる。
2. **最優先出力である Apple Vision Pro から Quest・Desktop・配信まで妥協なき空間体験を届ける**:
   - 最終出力の優先順位は **Apple Vision Pro > MacApp > Meta Quest (OpenXR) / Windows ネイティブ / Web ブラウザ・YouTube/OBS 配信** とする。
   - 平面 2D 映像の合成ではなく、人が等身大で中に立ち頭上の発光グリッドを見上げられる実寸立体空間の状態（State）を正本とし、そこにシネマティックなカメラワークを添えることで立体没入と平面配信の双方を一本の空間から導出する。
3. **表現の自由度・拡張性を「青天井」に保つ**:
   - ハードウェア Ray Tracing、Bindless、Dynamic Foveated Rendering、EDR 高輝度発光、ボリューメトリック表現、将来の Neural / Gaussian 描画までフレームワークの制約なく拡張できる自前基盤を持つ。

## Scope

### In Scope（M0: 初期仕様・設計と Workspace 骨格）
- `DarkNight` 全体のアーキテクチャ仕様・設計の明文化（M0〜M3 ロードマップを含む）
- 原風景である地下バンカー空間定義 `clubs/bunker.kdl`（`floor-burst` の `.club` スロットと上位互換を持ちつつ、HDR 発光グリッド・ボリューメトリック・Slang シェーダ指定を備える KDL スキーマ）
- `lnx` 経由の **AKAI LPD8 mk2（8 Pads × 8 Knobs）** と 1 対 1 で対応する操作卓の状態・マッピング純粋計算モデル
- 実時間 `TimeUs` 基準の共鳴評価（バンドの `.energy` / `.pulse` / `.cue` と手動 Override / Blackout / Flash の合成）
- 表現上限を作らない薄い自前 RHI 境界（`night-rhi`）と宣言的 Render Graph の依存解決・バリア導出計算（`night-graph`）の骨格構築

### Out of Scope（後続マイルストーンおよび初期非対象）
- **M1 で実装**: macOS 生 Metal 3/4 バックエンド・`slangc` 実コンパイルパイプライン・Mac EDR 高輝度ウィンドウ実描画
- **M2 で実装**: `floor-burst` Unison QUIC 実接続・`lnx-client` による LPD8 mk2 実機入出力・操作卓 GUI
- **M3 で実装**: Apple Vision Pro（`CompositorServices`）および Meta Quest（`OpenXR` + 生 Vulkan）実機ブリッジ
- **初期フェーズ対象外**: エンドユーザー向けの 3D / KDL GUI エディタ、事前打ち込み型の自動再生タイムラインシーケンサー

## Requirements

### REQ-DN-001: 原風景 `bunker.kdl` と上位互換 Blueprint モデル
**Acceptance Criteria:**
- [x] KDL v2（`club-kdl`）で記述された `clubs/bunker.kdl` から、空間環境（`ambient`・フォグ異方性）、カメラリグ群（`wide` / `low-grid` / `silhouette` / `closeup`）、および天井発光グリッドを含む Entity 群（Slang モジュール指定・HDR 輝度・スロット束縛）を型安全にパースできる。
- [x] `bunker.kdl` は `floor-burst` の `.club` スロット規約と後方互換を保ち、未知または未指定の拡張属性があっても破綻しない。

### REQ-DN-002: LPD8（8 Pads × 8 Knobs）1 対 1 演奏サーフェスと Override 制御
**Acceptance Criteria:**
- [x] 8 個の連続ノブ（K1〜K8：天井グリッド輝度、グリッド密度、シルエット逆光、フォグ濃度、色温度、カメラ周回速度、共鳴ブレンド量、マスターディマー）を `[0.0, 1.0]` に正規化して保持・更新できる。
- [x] 8 個のパッド（P1〜P8：4 カメラカット切替、`BLACKOUT` トグル、`FLASH / RAGE` モメンタリ発火、`CUE` 送出、`AUTO RESONANCE` 手動 Override 一括解除）の状態遷移を純粋関数で扱える。

### REQ-DN-003: 実時間 `TimeUs` 共鳴評価と安全な時刻演算
**Acceptance Criteria:**
- [x] `TimeUs`（マイクロ秒 `i64`）同士の差分計算でオーバーフローを起こさず、Free-Time（BPM なし）でも経過実時間と `.energy` / `.cue` から空間の呼吸・閃光減衰を導出できる。
- [x] ノブ操作による明示 Override 中はその値を優先し、Override 解除時は `.energy` / `.cue` の受動共鳴へ滑らかに復帰する。非有限値（NaN / Inf）は境界で必ず無害化される。

### REQ-DN-004: 天井を作らない薄い自前 RHI 契約（`night-rhi`）
**Acceptance Criteria:**
- [x] バックエンド種別（`Metal` / `Vulkan` / `WebGpu` / テスト用 `Null`）とデバイス能力（ハードウェア Ray Tracing、Bindless、EDR/HDR 出力、Dynamic Foveation、Multiview ステレオ）を明示的に表現でき、下位バックエンドの未対応機能が上位 API 全体の表現を制限しない。
- [x] Slang シェーダモジュールから各ネイティブターゲット（`Msl` / `Spirv` / `Wgsl`）へのエントリポイント記述を保持できる。

### REQ-DN-005: 宣言的 Render Graph のトポロジ解決（`night-graph`）
**Acceptance Criteria:**
- [x] 複数の描画・コンピュートパス（例：`ShadowRayQuery` → `BunkerGeometry` → `VolumetricGridLight` → `HdrBloomToneMap`）の仮想リソース読み書き依存から、実行順序をトポロジカルソートで一意・決定論的に導出できる。
- [x] 未定義リソースの参照や循環依存（サイクル）をコンパイル時にエラーとして検出できる。

## Status log

- 2026-12-02: M0 初版 Draft 作成（`mem_1ChcmMvzK86bmebbmYkUvZ` の設計裁定に基づく初期仕様定義）。
- 2027-01-02: カテゴリ `Field Synthesizer` × 立ち位置 `Spatial Performance Instrument` の 2 層定義を反映し、編成人数を限定する「5人目の〜」表記を一般定義から撤去（`mem_1CideU52a2ENKrXMD23Y8D`）。
