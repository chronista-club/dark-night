# 08. visionOS `CompositorServices` × `night-ffi` × 非対称ステレオ Slang 設計

> **Status**: Active
> **Related**: spec 08 (`docs/spec/08-visionos-immersive-space.md`), `mem_1ChfL19xRwj9Jhkr6B8XEs`
> **対象**: `crates/night-core/src/{lib,vision_sync}.rs`, `shaders/bunker_scene.slang`, `crates/night-ffi/`, `crates/dark-night/src/main.rs`, `scripts/build-visionos-rust.sh`, `visionos/`

## Abstract

`DarkNight` の既存の 2 定数バッファ（`BunkerGpuUniforms` `256B` + `BunkerRigGpuBuffer` `2,816B`）のサイズを 1 バイトも変えずに、予約領域だった `monolithExtra.zw` と `customParams[5]`（スロット `21..24`）を活用して **Apple Vision Pro の非対称アイフラスタム投影**と **ハードウェア Reverse-Z 深度出力**を実現する。ネットワーク層は Tier-3 `visionOS` クロスコンパイルで C アセンブリ依存（`ring` 等）を持ち込まないよう、`night-ffi` は純粋計算（`night-core` + `night-script`、純粋 Rust `sha2` による HMAC-SHA256 を含む）のみとし、ソケット送受信は OS ネイティブ（Mac 側標準 UDP / visionOS 側 BSD UDP ノンブロッキングソケット）で 88 バイト固定長署名付きパケット `DNVP v2`（ローカル単体検証用のみ 72B `v1` 互換）をやり取りする。

## Architecture

```mermaid
flowchart TB
    subgraph Mac["macOS (Optional Live Console)"]
        LPD8["lnx MiniLab mkII / LPD8 mk2"] --> DN["DarkNight (--vision-target + token)"]
        Burst["club-field (~hq) / floor-burst"] --> DN
        DN -->|"88B UDP 'DNVP v2' (HMAC-SHA256) @ 60-120Hz"| Net(("Local Wi-Fi"))
    end

    subgraph VisionPro["Apple Vision Pro (DarkNightVision.app)"]
        UI["SwiftUI Control Window<br/>(Enter Bunker / Mac Remote Sync Toggle & Key)"]
        CS["CompositorServices LayerRenderer<br/>(WorldTrackingProvider 6DoF + 2 Eyes)"]
        UDP["Non-blocking UDP Listener (:7889, Default OFF)"]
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

## `DNVP` UDP 同期パケット（v1: 72B ローカル検証用 / v2: 88B HMAC-SHA256 認証付き実機同期）

| Offset | Size | 内容 |
|---|---|---|
| `0..4` | `4B` | Magic `"DNVP"`: v1 = `[b'D', b'N', b'V', 1]` (72B), **v2 = `[b'D', b'N', b'V', 2]` (88B 署名付き)** |
| `4..8` | `4B` | Flags (`bit0`: Blackout, `bit1`: Pattern Bypass, `bit2..5`: Active Camera `0..3`) |
| `8..16` | `8B` | Sequence Counter (`u64`) |
| `16..24` | `8B` | Sender `playhead_us` (`i64`) |
| `24..56` | `32B` | `knobs[0..8]` effective unit values (`f32 × 8`) + override mask in `68..69` |
| `56..68` | `12B` | `energy_rms: f32`, `energy_peak: f32`, `pulse_bpm: f32` |
| `68..72` | `4B` | `override_mask: u8`, `pattern_index: u8` (`255` = off), `flash_seq: u8`, `cue_seq: u8` |
| `72..88` | `16B` | **(`DNVP v2` のみ) `HMAC-SHA256(secret, bytes[0..72])[0..16]` 定数時間検証タグ** |

`DarkNightVision`（visionOS）は起動時に `SecRandomCopyBytes`（`errSecSuccess` 必須、失敗時は同期有効化を拒否して fail-closed）で **メモリ上のみのエフェメラル 128-bit CSPRNG セッション鍵**を生成して `night_engine_set_dnvp_secret` に設定する一方、リモート UDP 待受（`:7889`）は **既定 OFF** とし、ユーザーが明示的に `Mac Remote Sync` を ON にしたときのみソケットをバインドする（`UserDefaults` 等への鍵永続化は一切行わないため、アプリ再起動時に前セッションの傍受パケットが通る経路自体が存在しない）。
- **偽造・短小パケットフラッド・リプレイ対策**:
  - 受信ドレインは 1 フレームあたりの処理件数を最大 64 パケットに制限し、88 バイト以外の不正長データグラムは `continue` で読み飛ばす（不正長 1 パケットでそのフレームのドレインが中断されないようにし、かつ単一フレームでのソケット読み出し回数を上限拘束する）。
  - `DNVP v2`（`dnvp_secret` 設定時）では HMAC-SHA256 定数時間検証（厳密 88 バイト一致）に加え、同一ペアリング鍵の有効期間中（`advance_frame` が 2.5 秒以上の無通信タイムアウトを通過した後や、ローカル `Story` Play 操作の後も含め、`Rotate Key` で鍵が変更されるまで `last_remote_seq` を保持）に **`seq` の厳密単調増加（`pkt.seq > prev_seq`）** を強制する。Mac 側送信器（`DarkNight for Mac` および CLI `dark-night`）は起動時の UNIX エポックマイクロ秒（`unix_us << 12`）から `seq` を採番するため、Mac アプリ再起動時も自然に単調増加を維持しつつ、傍受済み署名パケットの再送・交互リプレイを拒否する（送信機の時計巻き戻し時やセッション失効時は Vision Pro 側の `Rotate Key` で鍵更新と `last_remote_seq` リセットを行う）。
  - 純粋 Rust `sha2` のみで実装しているため、C アセンブリ依存ゼロの `visionOS -Z build-std` 境界を維持する。

## やってはいけない

- **`fsMain`（デスクトップ用）に `SV_Depth` を付けない**: macOS オフスクリーンパスは Depth Attachment を持たないため、必ず `fsMain`（Color のみ）と `fsMainStereo`（Color + Depth）の 2 エントリに分離し、内部の `evalBunkerScene` 関数を共有する。
- **`night-ffi` に `winit` / `coremidi` / `quinn` / `objc2-app-kit` を依存させない**: `aarch64-apple-visionos` クロスビルドを純粋 Rust + `cc`（Luau C++）だけで確実に通すため、`night-ffi` の依存は `night-core` と `night-script` のみに限定する。

## Status log

- 2026-12-04: 初版作成（visionOS `CompositorServices` + `night-ffi` + 非対称ステレオ Slang 設計）。
- 2026-12-29: L4 防御監査反映（`mem_1CiUUHMrLzdykKhENDyDdy`, F-20 — `DNVP v2` 88B HMAC-SHA256 認証タグ導入と `DarkNightVision` 起動時 UDP 待受の既定 OFF 化）。
