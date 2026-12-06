# 02. Apple Vision Pro (`visionOS`) ビルド・空間ダイブ・Mac 連携ガイド

> **Status**: Active
> **Related**: spec 08 (`docs/spec/08-visionos-immersive-space.md`), design 08 (`docs/design/08-visionos-immersive-space.md`), spec 10 (`docs/spec/10-standalone-demo-and-i18n.md`), guide 01 (`docs/guide/01-getting-started.md`)
> **対象**: `scripts/build-visionos-rust.sh`, `visionos/`, `crates/night-ffi`, `crates/dark-night`

## Overview

`DarkNightVision` は Apple Vision Pro の Full Immersive Space（`CompositorServices` + 生 Metal）上で実寸の地下バンカー空間を描画するネイティブアプリである。単体での 32 秒ショーケース再生と、Mac 側 `dark-night`（LPD8 演奏 + `floor-burst` 共鳴）からの Wi-Fi ライブ同期の双方に対応する。

## Prerequisites

- macOS + Xcode（`visionOS` SDK ＆ `visionOS Simulator` ランタイム導入済み）
- Rust `nightly` ツールチェーン（`aarch64-apple-visionos` / `aarch64-apple-visionos-sim` の `-Z build-std` 用）
- `slangc` および `xcodegen`

## 1. ビルド手順（Rust `libnight_ffi.a` + Slang MSL 生成 + Xcode プロジェクト生成）

```bash
# Simulator 向け + 実機向けの両方の静的ライブラリと Metal シェーダ・Xcode プロジェクトを一括生成
./scripts/build-visionos-rust.sh

# Apple Vision Pro Simulator 向けに CLI ビルド検証する場合
xcodebuild -project visionos/DarkNightVision.xcodeproj \
  -scheme DarkNightVision \
  -sdk xrsimulator \
  -configuration Release \
  build
```

## 2. 実機 Apple Vision Pro / Simulator での起動

1. Xcode で `visionos/DarkNightVision.xcodeproj` を開く：
   ```bash
   open visionos/DarkNightVision.xcodeproj
   ```
2. 実行先デバイスとして **`MakotoのApple Vision Pro`**（実機）または **`Apple Vision Pro` Simulator** を選択し、`Cmd + R` で起動する（Signing & Capabilities の Team にご自身の Apple Developer Team が設定されていることを確認）。
3. 目の前に浮くランチャーウィンドウの **「Enter The Bunker (Full Space)」** をタップすると、周囲が実寸の地下バンカーに切り替わり、頭上 4.6m に 112 枚の発光グリッドが広がる。
4. ランチャー上で以下をいつでも操作できる：
   - **3言語ライブ切替ピッカー（`English` [初回既定] / `日本語` / `Deutsch`）**（再起動なしで全 UI ラベルが切り替わり、`UserDefaults` に保持される。`Story` / `Pattern` / `BPM` / `Flash` 等の国際共通語彙はそのまま維持）
   - **Story Play / Pause / Rewind**（既定で 32 秒の暗転開幕ショーケースが自動再生）
   - **Standalone Performance（単体空間演奏）**（Mac や MIDI 機材が無くても、`Demo 124 BPM` トグル、`Flash` トリガー、`Ceiling Intensity` / `Accent Mix` スライダー、`Reset` でバンカー空間を直接造形可能）
   - **Pattern 切替**（全 8 種の `.luau` パターンを即座に切替）
   - **Micro-OLED Comfort Exposure スライダー**（Micro-OLED 上で一番気持ちいい暗部の締まりに微調整）

## 3. Mac 側の LPD8 演奏 ＆ `floor-burst` とリアルタイム同期する（Live Jam）

Vision Pro のランチャーに表示されている受信ポート（`:7889`）に対し、同じ Wi-Fi 上の Mac から `--vision-target <VisionProのIP>:7889` を付けて `dark-night` を起動する：

```bash
cargo run --release -p dark-night -- --vision-target 192.168.1.50:7889
```

Mac に繋がった実機 `AKAI LPD8 mk2`（`lnx` 経由）のノブ・パッド操作、パターン切替、および `floor-burst` の音の `.energy` / `.pulse` / `.cue` が Vision Pro 内のバンカー空間へそのままリアルタイム反映される。
