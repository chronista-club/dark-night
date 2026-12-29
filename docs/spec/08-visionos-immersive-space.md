# 08. M3: Apple Vision Pro (`visionOS`) Full Immersive Space 展開

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 05 (`docs/spec/05-luau-script-patterns.md`), spec 06 (`docs/spec/06-story-and-capture.md`), spec 07 (`docs/spec/07-shader-fx-and-video-export.md`), `mem_1Chc2LeUbgKnpuJuTPTF3C`, `mem_1Cheargo4MacqAumj39Hhg`, `mem_1ChfL19xRwj9Jhkr6B8XEs`
> **対象**: `crates/night-core/src/{lib,vision_sync}.rs`, `shaders/bunker_scene.slang`, `crates/night-ffi/`, `crates/dark-night/src/main.rs`, `scripts/build-visionos-rust.sh`, `visionos/`

## Abstract

`DarkNight` の最優先出力ターゲットである **Apple Vision Pro (`visionOS`)** 向けに、`CompositorServices` + 生 Metal + Rust `night-ffi`（`night-core` + `night-script` Luau エンジン内蔵）による等身大 **Full Immersive Space** アプリケーションを構築する。
単体起動のみで [showcase_32s.kdl](../../stories/showcase_32s.kdl) および全 8 種の `.luau` パターンを頭上 4.6m の実寸地下バンカー空間として 90/96fps 両眼ステレオ体験できるほか、Vision Pro 側で `Mac Remote Sync`（既定 OFF）を有効化して発行されるペアリング鍵を用い、Mac 側 `DarkNight for Mac` または `dark-night --vision-target <IP:7889> --vision-token <KEY>` からの低遅延・認証付き UDP ミラーパケット（`DNVP v2` 88B HMAC-SHA256）を受信して実機 MIDI 演奏および `club-field` / `floor-burst` 共鳴とリアルタイム連動できるハイブリッド構成を提供する。

## Motivation

1. **実寸立体空間での「バンカーの原風景」の完成**:
   - 平面モニター上の仮想カメラではなく、演者・観客が自分の足で地下バンカーのコンクリート床に立ち、頭上に広がる 112 枚の発光グリッドと黒曜石モノリスを自然に見上げ・歩き回れる体験を実現する。
2. **シェーダ・Luau・Story の完全共通化（二重管理ゼロ）**:
   - [bunker_scene.slang](../../shaders/bunker_scene.slang) と [hdr_post.slang](../../shaders/hdr_post.slang)、および `night-core` / `night-script` をそのまま `visionOS` に持ち込むことで、Mac で作った `.luau` パターンや `story.kdl` が一切の書き直しなく Vision Pro で動く。
3. **単体ショーケースと Mac 演奏卓連動の両立**:
   - 出先やデモでは Vision Pro 1 台だけで即座に 32 秒ショーケースを再生でき、スタジオでは Mac + `lnx` LPD8 + `floor-burst` の空間ステージとして合流できる。

## Scope

### In Scope
- **非対称ステレオフラスタム ＆ 6DoF アイポーズ対応 (`night-core` + `bunker_scene.slang`)**:
  - `EyeViewPose`（ワールド座標位置・基底ベクトル・非対称視野角タンジェント `[left, right, top, bottom]`・Reverse-Z 深度投影係数）による `BunkerGpuUniforms` / `BunkerRigGpuBuffer` 上書き。
  - `shaders/bunker_scene.slang` に Vision Pro Reprojection 用のハードウェア深度出力エントリ `fsMainStereo`（`SV_Target` + `SV_Depth`）を追加（既存デスクトップ `fsMain` と実装を完全共有）。
- **C ABI ブリッジクレート `crates/night-ffi`**:
  - `night-core` + `night-script` + 同梱 `.kdl` / `.luau` アセットを内包し、`aarch64-apple-visionos` / `aarch64-apple-visionos-sim` 静的ライブラリ（`libnight_ffi.a`）として公開。
- **Mac → Vision Pro 低遅延・認証付き UDP 同期 (`DNVP v2` 88-byte HMAC-SHA256 パケット)**:
  - Vision Pro 側の `Mac Remote Sync`（既定 OFF）を明示有効化して発行される 128-bit CSPRNG ペアリング鍵を用い、`DarkNight for Mac`（`Produce` ステージで設定し `Play` / `Edit` ステージ描画ループで送出）または `dark-night --vision-target <HOST:PORT> --vision-token <KEY>` から Mac 側の MIDI 演奏状態、選択中パターン、および `club-field` / `floor-burst` 共鳴（`rms` / `peak` / `bpm` / `cue`）を Vision Pro へ認証付きリアルタイム送出。
- **`visionos/` ネイティブアプリ (`CompositorServices` + SwiftUI ランチャー)**:
  - ランチャー Window（Immersive Space 入退室、Story Play/Pause/Rewind、8 パターン選択、Micro-OLED 用マスターディマー調整、UDP リモート同期ステータス表示）
  - `CompositorServices` `ImmersiveSpace`（`WorldTrackingProvider` 6DoF トラッキング + 両眼ステレオ 2 パス HDR 描画 + `depth32Float` 出力）
  - `scripts/build-visionos-rust.sh` + `visionos/project.yml`（`xcodegen`）による再現可能な Simulator / 実機ビルド

### Out of Scope
- Meta Quest (`OpenXR` + Vulkan) 実装
- Vision Pro 単体での `lnx` USB MIDI 直結（LPD8 演奏は Mac 側 `dark-night` 経由で同期）

## Requirements

### REQ-M3-001: 非対称ステレオフラスタムと 6DoF アイポーズ導出・深度シェーダ
**Acceptance Criteria:**
- [x] `EyeViewPose` により左右眼それぞれの非対称タンジェント（`tan_left != tan_right`, `tan_top != tan_bottom`）と任意の頭位置・向きを `256B` + `2,816B` 定数バッファへ無損失エンコードでき、対称フラスタム時は従来デスクトップ計算と一致する。
- [x] `shaders/bunker_scene.slang` の `fsMain` と `fsMainStereo` がともに `slangc -target metal` でエラー・警告なく MSL にコンパイルできる。

### REQ-M3-002: `night-ffi` C ABI と Mac ⇄ Vision Pro `DNVP` パケット往復
**Acceptance Criteria:**
- [x] `night-ffi` ライフサイクル（生成・Story 進行・パターン切替・ディマー操作・`DNVP v2` 88B HMAC-SHA256 署名検証およびリプレイ拒否・両眼バッファ書き出し・破棄）が安全性テストを通過し、`aarch64-apple-visionos-sim` および `aarch64-apple-visionos` 向けに静的リンク可能にビルドできる。

### REQ-M3-003: `visionOS` アプリビルドと Simulator / 実機空間検証
**Acceptance Criteria:**
- [x] `scripts/build-visionos-rust.sh` と `xcodegen` により生成された `DarkNightVision.xcodeproj` が `visionOS Simulator` および `visionOS` 実機ターゲット向けに `xcodebuild` でコンパイル成功する。
- [ ] Apple Vision Pro（Simulator / 実機）で Full Immersive Space に入り、バンカー空間の立体視とショーケース展開を確認できる（実機確認待ち）。

## Status log

- 2026-12-04: 初版作成（`mem_1ChfL19xRwj9Jhkr6B8XEs` に基づく Apple Vision Pro M3 仕様）。
- 2026-12-29: L4 防御強化反映（`mem_1CiUUHMrLzdykKhENDyDdy`, F-20 — `Mac Remote Sync` の起動時既定 OFF 化と 88-byte `DNVP v2` HMAC-SHA256 ペアリング認証・単調 `seq` リプレイ防御へ更新）。
