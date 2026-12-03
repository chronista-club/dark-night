# 01. Getting Started — DarkNight 起動・ライブ試奏・検証ガイド

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 02 (`docs/spec/02-bunker-metal-renderer.md`), design 02 (`docs/design/02-metal-slang-bunker.md`)
> **対象**: `Cargo.toml`, `clubs/bunker.kdl`, `shaders/`, `crates/dark-night`

## Overview

`DarkNight`（`dark-night`）の macOS 生 Metal（EDR HDR 対応）ライブ試奏ウィンドウの起動方法、キーボード操作、オフスクリーン PNG レンダリング、およびテスト手順を示す。

## Prerequisites

- macOS（Apple Silicon Metal 対応 GPU）
- Rust `1.85+`（`edition = "2024"` 対応ツールチェーン）
- Khronos Slang CLI `slangc`（`PATH` 上、または環境変数 `SLANGC` でパス指定）

## Usage

### 1. macOS ライブ試奏ウィンドウの起動（EDR HDR）

```bash
cargo run --release -p dark-night
```

#### キーボード試奏コントロール

| キー | 対応 LPD8 操作 | 効果 |
|---|---|---|
| `1` / `2` / `3` / `4` | `P1`〜`P4` | カメラ切替（`wide` / `low-grid` / `silhouette` / `closeup`） |
| `↑` / `↓` | `K1 (CeilingIntensity)` | 天井メイン 2 色の HDR 光量を増減 |
| `←` / `→` | `K2 (GridDensity)` | 点灯するグリッドパネルの密度を増減 |
| `[` / `]` | `K3 (AccentMix)` | アクセント 3 色（アンバー・シアン・クリムゾン）の出現率と輝度を増減 |
| `-` / `=` | `K4 (FloorReflection)` | コンクリート床への天井映り込み（反射率・濡れ感）を増減 |
| `,` / `.` | `K5 (ColorTemperature)` | 色温度シフト（暖色 ⇔ 寒色） |
| `B` | `P5 (Blackout)` | 即時暗転トグル |
| `Space` または `F` | `P6 (Flash)` | モメンタリ HDR 閃光トリガー |
| `R` | `P8 (ReleaseOverrides)` | 手動ノブ Override を時定数付きで滑らかに解除 |
| `Esc` | — | ウィンドウを終了 |

### 2. オフスクリーン GPU PNG フレーム出力

任意のカメラ・ツマミ設定で Metal GPU レンダリング結果を PNG 画像として保存できる：

```bash
cargo run -p dark-night -- --dump-frame /tmp/bunker.png --width 1920 --height 1080 --camera 1
cargo run -p dark-night -- --dump-frame /tmp/bunker-accents.png --main-intensity 0.06 --accent-mix 0.95 --floor-reflection 0.90
```

### 3. ヘッドレス構文・Render Graph 検査とテスト実行

```bash
cargo run -p dark-night -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Troubleshooting

- **`slang compilation failed` エラーが出る場合**: `which slangc` で `slangc` が見つかるか確認し、カスタムパスにある場合は `SLANGC=/path/to/slangc cargo run -p dark-night` を指定する。
- **`missing root 'club' node in blueprint` エラーが出る場合**: 指定した `.kdl` ファイルの最上位に `club "<name>" { ... }` ノードが存在するか確認する。
