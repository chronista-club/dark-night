# 01. DarkNight 空間エンジン・操作卓・Workspace 設計

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), `mem_1ChcmMvzK86bmebbmYkUvZ`, `mem_1ChcmjBajKJAQLnnTaUdYB`
> **対象**: `Cargo.toml`, `clubs/bunker.kdl`, `crates/night-core/src/`, `crates/night-rhi/src/`, `crates/night-graph/src/`, `crates/dark-night/src/`

## Abstract

spec 01 で定義した「表現の自由度・拡張性に天井を作らない空間演奏楽器」を実現するため、`dark-night` を 4 クレート構成の Pure Rust Workspace として設計する。
データと純粋計算（`night-core`・`night-graph`）、ネイティブ GPU 境界（`night-rhi`）、および外部 I/O・アプリ統合（`dark-night`）を明確に分離し、Apple Vision Pro / Mac（生 Metal）から Meta Quest / Windows（生 Vulkan）、将来の WebGPU・配信出力まで単一の思想で拡張できる構造を定める。

## Architecture

```mermaid
flowchart TB
    subgraph Inputs["演奏入力 & バンド共鳴 (Actions)"]
        LPD8["AKAI LPD8 mk2 (lnx-client)<br/>8 Pads × 8 Knobs + Keyboard Fallback"]
        BurstIn["floor-burst State / Audio<br/>TimeUs + .energy / .pulse / .cue"]
    end

    subgraph Core["night-core (Pure Data & Calculations)"]
        Blueprint["SpaceBlueprint (bunker.kdl)<br/>HDR Grid / Volumetric / Camera Rigs"]
        Surface["ControlSurfaceState<br/>8 Knobs (Override) + 8 Pads (Cut/Blackout/Flash)"]
        Eval["evaluate_space(TimeUs)<br/>純粋シーン状態 & GPU Uniform 導出"]
    end

    subgraph Engine["空間描画エンジン骨格"]
        Graph["night-graph (Render Graph)<br/>DAG 依存解決・リソース遷移導出"]
        Slang["Khronos Slang Shaders (.slang)<br/>slangc → MSL / SPIR-V / WGSL"]
        RHI["night-rhi (Thin Custom RHI)<br/>Capabilities: RayTracing / Bindless / EDR / Foveation"]
    end

    subgraph Backends["ネイティブ出力先 (Priority Order)"]
        Metal["1. Apple Vision Pro (CompositorServices)<br/>2. MacApp (Metal 3/4 + EDR + Clean Feed)"]
        Vulkan["3. Meta Quest (OpenXR + Vulkan)<br/>4. Windows Native (Vulkan)"]
        Web["5. Web Browser (WebGPU Backend)"]
    end

    LPD8 --> Surface
    BurstIn --> Eval
    Blueprint --> Eval
    Surface --> Eval
    Eval -->|"FeedState (.club / grid / stage / camera)"| BurstIn
    Eval --> Graph
    Slang --> RHI
    Graph --> RHI
    RHI --> Metal
    RHI --> Vulkan
    RHI --> Web
```

### Workspace クレート分割と責務

| クレート | 分類 (Simplicity) | 責務（変わる理由） |
|---|---|---|
| `crates/night-core` | `data` + `calculations` | `SpaceBlueprint`（KDL パーサ）、`TimeUs`、共鳴シグナル、LPD8 `8×8` 操作卓状態、フレーム評価純粋関数 `evaluate_space`。外部 I/O や GPU API に一切依存しない |
| `crates/night-rhi` | `data` + 境界 `trait` | 薄い自前 RHI 抽象（`RhiDevice`, `TextureDesc`, `BufferDesc`, `ShaderModuleDesc`, `DeviceCapabilities`, `StereoTargetDesc`）。WebGPU の最大公約数に丸めず、Ray Tracing・Bindless・EDR・Foveation 等のネイティブ機能をそのまま通す |
| `crates/night-graph` | `data` + `calculations` | 宣言的 Render Graph。仮想リソース（Texture / Buffer）とパス（Read / Write）からトポロジカル実行順序とリソースバリア計画を純粋計算で導出する |
| `crates/dark-night` | `actions`（薄い接着剤） | CLI / アプリ起動、`clubs/bunker.kdl` 読み込み、各クレートの配線（M1 以降で Metal RHI 実装・`lnx`・`floor-burst` 接続を統合） |

### エコシステム境界（`floor-burst` Viewer との世代交代計画）

- `floor-burst` の通信・同期層（Unison QUIC、24/48 Audio、`TimeUs`、`.energy` / `.pulse` / `.cue`、Presence）はそのまま母艦として活きる。
- 一方、現行 `floor-burst` の初期検証用 SceneKit Viewer は Slang・HDR 発光・Vision Pro ImmersiveSpace・Meta Quest に対応できないため、まず `dark-night` 内で `night-rhi`・`night-graph` を UI 非依存の純粋クレートとして鍛え上げ、M1 で生 Metal + Slang 描画が確立した段階で `floor-burst` 側の Viewer も同じレンダラ基盤へ世代交代させる。

## Data Model

### 1. `SpaceBlueprint` と `clubs/bunker.kdl` (`crates/night-core/src/blueprint.rs`)
`floor-burst` の `ClubBlueprint`（`club` / `ambient` / `camera` / `entity`）と 100% 構文互換を保ちながら、以下の高品位空間パラメータをサポートする：
- `ambient`: `color`（基調闇色）、`fog-density`、`fog-anisotropy`（前方散乱係数 `-1.0..=1.0`、バンカーの闇を切り裂く光の筋の鋭さ）
- `entity`:
  - `model`: `primitive` (`"box"` / `"plane"` / `"cylinder"` / `"ceiling-grid"` 等)、`asset`（`.usdz` / `.glb`）、`size`
  - `grid`（任意の子ノード）: `rows` / `cols` / `gap` — 天井一面の白い発光グリッドパネル配列を構造的に表現する
  - `shader`: `kind`、`slang`（`shaders/*.slang` モジュールパス）、`metal`（後方互換パス）、`base-color`、`hdr-nits`（EDR ピーク輝度目安、既定 `100.0`、バンカー発光グリッドは `1000.0+`）
  - `light`: `kind`（`"area-rect"` / `"spot"` / `"omni"`）、`intensity`
  - `bind`: `slot`（`"ceiling"` / `"stage"` / `"silhouette"` 等）

### 2. LPD8 `8 Pads × 8 Knobs` 操作卓モデル (`crates/night-core/src/surface.rs`)
物理コントローラ `AKAI LPD8 mk2` と画面コンソールが共有する不変・純粋な操作モデル：

- **8 Knobs（連続値 `0.0..=1.0`、初期状態は `AutoResonance` 委譲または基準値、回した瞬間 `ManualOverride` 化）**:
  - `K1 (CeilingIntensity)`: 天井発光グリッドの主輝度（*"dying of the light"* 〜 全開 HDR 閃光）
  - `K2 (GridDensity)`: 点灯する天井グリッドパネルの密度・列開口率
  - `K3 (SilhouetteBacklight)`: バンカー奥からの逆光シルエット強度
  - `K4 (FogDensity)`: 闇とボリューメトリックフォグの濃度
  - `K5 (ColorTemperature)`: 色温度（冷徹なスチールブルー `4500K〜9000K` 〜 緊迫のアンバー）
  - `K6 (CameraOrbit)`: アクティブカメラの移動・周回速度
  - `K7 (ResonanceBlend)`: バンドの `.energy` が空間を揺らす共鳴感度
  - `K8 (MasterDimmer)`: 空間全体の最終マスターディマー
- **8 Pads（離散アクション）**:
  - `P1`〜`P4`: カメラカット即時切替（`0: wide`, `1: low-grid`, `2: silhouette`, `3: closeup`）
  - `P5 (Blackout)`: 即時暗転トグル（ON の間はマスター輝度を漆黒へ落とす）
  - `P6 (Flash)`: モメンタリ閃光トリガー（押下時刻 `TimeUs` を記録し、鋭い HDR フラッシュと指数減衰を生む）
  - `P7 (SendCue)`: バンドと Viewer へ `.cue` アイコンタクトを発火するトリガー
  - `P8 (ReleaseOverrides)`: K1〜K6 の手動 Override を一括解除し、バンドの `.energy` 自動共鳴へ戻す

### 3. Render Graph (`crates/night-graph`) と薄い RHI (`crates/night-rhi`)
- `night-rhi`:
  - `BackendApi` (`Metal`, `Vulkan`, `WebGpu`, `Null`)
  - `DeviceCapabilities`: `ray_tracing`, `bindless_resources`, `edr_hdr_display`, `dynamic_foveation`, `multiview_stereo`, `max_push_constant_bytes`
  - `ShaderTarget` (`Msl`, `Spirv`, `Wgsl`) と Slang モジュールエントリ定義
- `night-graph`:
  - 各 `PassNode` は `reads: Vec<ResourceId>` と `writes: Vec<ResourceId>` を宣言する。
  - `RenderGraph::compile()` は Kahn のアルゴリズムで決定論的なトポロジカル順序と各パス間の `ResourceBarrier`（`Write -> Read` 遷移）を純粋計算で生成する。バンカーの標準構成（`ShadowRayQuery` → `BunkerGeometry` → `VolumetricGridLight` → `HdrBloomToneMap`）をそのままグラフとして検証できる。

## Implementation

### マイルストーン展開（M0 → M3）
1. **M0（本設計の範囲）**: 4 クレートの Workspace を構築し、`bunker.kdl` パース、LPD8 操作卓と `TimeUs` 共鳴計算、RHI 能力記述、Render Graph コンパイラをすべて単体・連携テスト（TDD）で固める。
2. **M1**: `night-rhi` の `macos` feature 下に Objective-C / Metal 3 バインディングと `slangc` ビルドスクリプトを実装し、Mac EDR ウィンドウにバンカー空間を描画する。
3. **M2**: `dark-night` に `floor-burst` QUIC クライアントと `lnx-client`（`gear "lpd8"`）を接続する。
4. **M3**: visionOS `CompositorServices` Swift シェル（C-FFI 経由で `MTLTexture` と両目 Pose を注入）および Quest `OpenXR` + `ash` Vulkan バックエンドを追加する。

## やってはいけない

- **WebGPU / モバイルの最大公約数で RHI の表現に蓋をしない**: Web ブラウザで動かない機能（Ray Tracing、EDR 高輝度、Dynamic Foveation）を RHI から削ってはならない。`DeviceCapabilities` で分岐し、Vision Pro やハイエンド環境では 100% ネイティブ機能を解放する。
- **`TimeUs`（`i64`）同士を直接 `-` で引き算しない**: 極端な境界値でオーバーフロー panic を起こすため、時刻差分は必ず `i128` へ昇格してから減算する（`floor-burst` design 05 と同一規律）。
- **GPU Uniform やシーン評価値に `NaN` / `Infinity` を流さない**: 外部から届く `.energy` / `.pulse` やノブ入力に非有限値が混入しても、境界で必ずクランプ・正規化し、GPU 側のブラックアウト事故（NaN 伝播による Bloom 全画面破損）を防ぐ。特に極端な正の有限 BPM（`f64::MAX` 等）と `orbit_speed = 0.0` の積による `Infinity * 0.0 == NaN`、および空 `cameras` スライス参照 panic を必ず防御する。
- **`P8 (ReleaseOverrides)` でマスター系ノブ（`K7 ResonanceBlend`・`K8 MasterDimmer`）をリセットしない、また 1 フレームでステップジャンプさせない**: マスターディマーを絞っている演奏中に `P8` を押した際、100% 輝度へ暴発してはならない。解除対象はシーン変調ノブ（`K1`〜`K6`）のみとし、解除時刻 `TimeUs` から時定数付きの指数補間で受動共鳴へ滑らかに復帰させる。
- **固定 BPM クロックを必須前提にしない**: BPM が `None` の Free-Time でも、実時間 `TimeUs` と `.energy` / `.cue` だけでカメラ呼吸・閃光減衰・グリッド発光が滑らかに動作しなければならない。
- **物理 LPD8 未接続時に起動失敗させない**: `lnx-server` や LPD8 が不在の環境でも、同じ `ControlSurfaceState` をキーボード・GUI から操作して単体演奏できなければならない。

## Status log

- 2026-12-02: M0 初版 Draft 作成（Pure Rust Workspace + Thin RHI + Render Graph + Slang + LPD8 `8×8` アーキテクチャを策定）。
- 2026-12-03: M1（design 02）にて `K3` を `AccentMix`（後方互換別名 `SilhouetteBacklight`）、`K4` を `FloorReflection`（後方互換別名 `FogDensity`）へ洗練。
