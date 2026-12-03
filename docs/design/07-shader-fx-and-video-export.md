# 07. Slang `customParams` 空間エフェクト × ゼロ再確保 Metal MP4 書き出し設計

> **Status**: Active
> **Related**: spec 07 (`docs/spec/07-shader-fx-and-video-export.md`), `mem_1Cheargo4MacqAumj39Hhg`, `mem_1Chei4L2oBseVaK75qKouP`
> **対象**: `shaders/bunker_scene.slang`, `patterns/05..08*.luau`, `stories/showcase_32s.kdl`, `crates/night-rhi/src/metal.rs`, `crates/dark-night/src/{video_export,lib,main}.rs`

## Abstract

既に `BunkerRigGpuBuffer`（`2,816 bytes`、`[[buffer(1)]]`）内に確保済みの `custom_params: [[f32; 4]; 6]` を Slang シェーダ内の 3 系統のプロシージャル空間エフェクトへ割り当てる。動画書き出しでは単一の `MetalBunkerRenderer` と単一の `Vec<u8>` リードバックバッファを全フレームで使い回し、`ffmpeg` サブプロセスの標準入力へ `rawvideo (rgba)` を直接ストリーム供給することで、32 秒 × 60fps = 1,920 フレームを高速・決定論的に H.264 MP4 化する。

## Architecture

```mermaid
flowchart LR
    Story["stories/showcase_32s.kdl<br/>(32.0s Dark -> Climax)"] --> Session["StoryPlayer::advance<br/>(dt = 1_000_000 / fps us)"]
    Res["Synthetic Musical Resonance<br/>(124 BPM Pulse + Envelope)"] --> Bank["PatternBank<br/>(01..08.luau)"]
    Session --> Bank
    Bank -->|"cells[168] + custom_params[24]"| Metal["MetalBunkerRenderer<br/>(Reusable RGBA8 Readback)"]
    Metal -->|"rawvideo RGBA pipe"| Ffmpeg["ffmpeg libx264<br/>(yuv420p CRF 17 MP4)"]
```

## `gRig.customParams` レイアウト規約

すべてのスロットは既定値 `0.0` で無効（恒等変換）となるよう設計する。

| Luau index (`rig:set_custom`) | Slang `gRig.customParams` | 役割 |
|---|---|---|
| `1` | `customParams[0].x` | **ルーバー走査線強度** (`0.0..=1.0`) — 各天井パネル内の細かい明暗シャッター縞（床反射にも自動反映） |
| `2` | `customParams[0].y` | **走査線空間周波数** (`1.0..=32.0`、`<= 0.1` 時は既定 `8.0`) |
| `3` | `customParams[0].z` | **走査線・プラズマ進行位相** (`rad`) |
| `4` | `customParams[0].w` | **サブパネル・プラズマ揺らぎ強度** (`0.0..=1.0`) — パネル内部の有機的なコースティクス濃淡 |
| `5` | `customParams[1].x` | **湿潤コンクリート音響リップル強度** (`0.0..=1.0`) — モノリス基部から広がる床面法線の微細水紋 |
| `6` | `customParams[1].y` | **床リップル進行位相** (`rad`) |
| `7` | `customParams[1].z` | **ボリューメトリック・レーザーカーテン強度** (`0.0..=1.0`) — 地下フォグを切り裂く光の縦幕 |
| `8` | `customParams[1].w` | **レーザーカーテン・スイープ位相** (`rad`) |
| `9` | `customParams[2].x` | **奥壁ホライゾンスリット拡張ブースト** (`0.0..=4.0`) — 暗闇の開幕で地平スリットを際立たせる |
| `10` | `customParams[2].y` | **モノリス黒曜石リム発光ブースト** (`0.0..=4.0`) |

## 動画書き出しパイプライン (`crates/dark-night/src/video_export.rs`)

- **決定論的タイムステップ**: フレーム `f`（`0..total_frames`）の時刻を `TimeUs(((f as f64 * 1_000_000.0) / fps as f64).round() as i64)` として厳密に算出し、実時間フレームレート揺らぎの影響を一切受けない。
- **音楽的シンセティック共鳴**: オフライン書き出しでも `.luau` パターン内の `inp.energy_rms` / `inp.energy_peak` / `inp.bpm` が躍動するよう、`124.0 BPM` のビートエンベロープと進行度に応じた音楽的ダイナミクス（開幕は静寂、中盤から 4 つ打ちパルスが立ち上がり、Drop 区間で最大共鳴）を生成して供給する。
- **ゼロ再確保リードバック**: `MetalBunkerRenderer::render_rgba8_frame_with_rig_into(&mut rgba_buf)` で 1 枚の CPU バッファを再利用し、`BufWriter<ChildStdin>` 経由で `ffmpeg` に流し込む。H.264 (`yuv420p`) の偶数解像度制約を満たすため、奇数幅・高さが指定された場合は自動的に 2 の倍数へ丸める。

## やってはいけない

- **`customParams == 0` のときに既存パターンの見た目を変えない**: `clamp(..., 0.0, ...)` で重みが `0.0` のときは分岐または `lerp(..., 0.0)` で従来式と完全一致させる。
- **フレームごとに `MetalBunkerRenderer` やテクスチャを再生成しない**: 1,920 フレームで毎回 Slang コンパイルと `MTLTexture` 生成を行うと数分かかるため、必ず 1 インスタンスのキャッシュ済みテクスチャを使い回す。
- **`ffmpeg` の `stdin` を閉じずに `wait()` しない**: 全フレーム書き込み後に必ず `stdin` を `drop` して EOF を伝えてから `child.wait_with_output()` で終了コードを検証する。

## Status log

- 2026-12-03: 初版作成（Slang `customParams` 空間エフェクトと決定論的 Metal MP4 書き出し設計）。
