# 08. visionOS `CompositorServices` × `night-ffi` × 非対称ステレオ Slang 設計

> **Status**: Active
> **Related**: spec 08 (`docs/spec/08-visionos-immersive-space.md`), `mem_1ChfL19xRwj9Jhkr6B8XEs`
> **対象**: `crates/night-core/src/{lib,vision_sync}.rs`, `shaders/bunker_scene.slang`, `crates/night-ffi/`, `crates/dark-night/src/main.rs`, `scripts/build-visionos-rust.sh`, `visionos/`

## Abstract

`DarkNight` の既存の 2 定数バッファ（`BunkerGpuUniforms` `256B` + `BunkerRigGpuBuffer` `2,816B`）のサイズを 1 バイトも変えずに、予約領域だった `monolithExtra.zw` と `customParams[5]`（スロット `21..24`）を活用して **Apple Vision Pro の非対称アイフラスタム投影**と **ハードウェア Reverse-Z 深度出力**を実現する。ネットワーク層は Tier-3 `visionOS` クロスコンパイルで C アセンブリ依存（`ring` 等）を持ち込まないよう、`night-ffi` は純粋計算（`night-core` + `night-script`）のみとし、ソケット送受信は OS ネイティブ（Mac 側標準 UDP / visionOS 側 BSD UDP ノンブロッキングソケット）で 72 バイト固定長パケット `DNVP` をやり取りする。

## Architecture

```mermaid
flowchart TB
    subgraph Mac["macOS (Optional Live Console)"]
        LPD8["lnx AKAI LPD8 mk2"] --> DN["dark-night (--vision-target)"]
        Burst["floor-burst (24/48 Audio + TimeUs)"] --> DN
        DN -->|"72B UDP 'DNVP' @ 60-120Hz"| Net(("Local Wi-Fi"))
    end

    subgraph VisionPro["Apple Vision Pro (DarkNightVision.app)"]
        UI["SwiftUI Control Window<br/>(Enter Bunker / Story / Pattern / Dimmer)"]
        CS["CompositorServices LayerRenderer<br/>(WorldTrackingProvider 6DoF + 2 Eyes)"]
        UDP["Non-blocking UDP Listener (:7889)"]
        FFI["libnight_ffi.a (Rust)<br/>night-core + night-script (Luau 8 patterns + StoryPlayer)"]
        Metal["Raw Metal Stereo Renderer<br/>Pass 1: fsMainStereo (RGBA16F + Depth32F)<br/>Pass 2: fsPost (Linear EDR RGBA16F)"]

        Net -.-> UDP
        UDP --> FFI
        UI --> FFI
        CS -->|"Head Matrix * Eye Transform + Tangents"| FFI
        FFI -->|"Per-Eye 256B + 2816B Buffers"| Metal
        Metal -->|"encodePresent"| CS
    end
```

## 非対称ステレオ投影と Reverse-Z 深度の数理

### 1. 非対称フラスタム（`tangents = [tanL, tanR, tanT, tanB]`）
`CompositorServices` の各 Eye View が持つ正の角度タンジェント `tanL, tanR, tanT, tanB > 0` に対し、NDC `(x, y) ∈ [-1, +1]^2` 上の視線オフセット `viewTan` は次式で与えられる：

- `halfSpanX = 0.5 * (tanR + tanL)`, `offsetX = 0.5 * (tanR - tanL)`
- `halfSpanY = 0.5 * (tanT + tanB)`, `offsetY = 0.5 * (tanT - tanB)`
- `viewTan.x = offsetX + ndc.x * halfSpanX`（`ndc.x = -1 => -tanL`, `ndc.x = +1 => +tanR`）
- `viewTan.y = offsetY + ndc.y * halfSpanY`（`ndc.y = -1 => -tanB`, `ndc.y = +1 => +tanT`）

これを既存バッファへ以下のように格納する：
- `camPosFov.w = halfSpanY`（対称時は `tanHalfFov`）
- `camRightAspect.w = halfSpanX / halfSpanY`（対称時は `aspect`）
- `gRig.monolithExtra.zw = (offsetX, offsetY)`（対称デスクトップ時は `(0.0, 0.0)` のため完全一致）

### 2. 6DoF 空間原点オフセット（Standing Origin in Bunker）
`visionOS` の `WorldTrackingProvider` 原点 `(0, 0, 0)`（床面高さ `y = 0`）に立ったユーザーが、バンカー中央通路の手前側でモノリス（`z = -4.5m`）と 5 対の柱列（`z = +6.0m .. -14.0m`）・頭上グリッド（`y = 4.6m`）に包まれるよう、ステージ基準オフセット `(0.0, 0.0, +4.5)` メートルを加算してワールド空間へ配置する。

### 3. Reverse-Z ハードウェア深度 (`fsMainStereo` / `SV_Depth`)
`CompositorServices` の投影行列 `P = drawable.computeProjection(viewIndex:)`（Metal NDC `z ∈ [0, 1]`, Reverse-Z: Near=`1.0`, Far=`0.0`）の成分 `m22 = P[2][2]`, `m32 = P[3][2]` を `gRig.customParams[5].xy`（スロット `21, 22`）へ渡し、フラグメントのカメラ前方距離 `viewDist = max(dot(hitPos - ro, camForward), 0.05)` から：
`svDepth = clamp(m22 + m32 / (-viewDist), 0.0, 1.0)`
（右手系カメラ空間 `z_view = -viewDist` に対する `z_clip / w_clip = (m22 * z_view + m32) / (-z_view) = -m22 - m32 / z_view = m22 - m32 / viewDist` — 符号規約を `depthProj = (ndcA, ndcB)` すなわち `svDepth = clamp(ndcA + ndcB / viewDist, 0.0, 1.0)` として統一：Reverse-Z 無限遠 Far=`0`, Near=`near` では `ndcA = 0.0, ndcB = near` で `viewDist = near => 1.0`, `viewDist -> ∞ => 0.0`！）を `drawable.depthTextures[eye]` に出力する。

## `DNVP` UDP 同期パケット（72 bytes 固定長 Little-Endian）

| Offset | Size | 内容 |
|---|---|---|
| `0..4` | `4B` | Magic `"DNVP"` + Version `1` (`[b'D', b'N', b'V', 1]`) |
| `4..8` | `4B` | Flags (`bit0`: Blackout, `bit1`: Pattern Bypass, `bit2..5`: Active Camera `0..3`) |
| `8..16` | `8B` | Sequence Counter (`u64`) |
| `16..24` | `8B` | Sender `playhead_us` (`i64`) |
| `24..56` | `32B` | `knobs[0..8]` effective unit values (`f32 × 8`) + override mask in `68..69` |
| `56..68` | `12B` | `energy_rms: f32`, `energy_peak: f32`, `pulse_bpm: f32` |
| `68..72` | `4B` | `override_mask: u8`, `pattern_index: u8` (`255` = off), `flash_seq: u8`, `cue_seq: u8` |

## やってはいけない

- **`fsMain`（デスクトップ用）に `SV_Depth` を付けない**: macOS オフスクリーンパスは Depth Attachment を持たないため、必ず `fsMain`（Color のみ）と `fsMainStereo`（Color + Depth）の 2 エントリに分離し、内部の `evalBunkerScene` 関数を共有する。
- **`night-ffi` に `winit` / `coremidi` / `quinn` / `objc2-app-kit` を依存させない**: `aarch64-apple-visionos` クロスビルドを純粋 Rust + `cc`（Luau C++）だけで確実に通すため、`night-ffi` の依存は `night-core` と `night-script` のみに限定する。

## Status log

- 2026-12-04: 初版作成（visionOS `CompositorServices` + `night-ffi` + 非対称ステレオ Slang 設計）。
