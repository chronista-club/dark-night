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
- （任意・実機コントローラ利用時）`lnx-server` 常駐環境 + `AKAI LPD8 mk2`（`lnx` の `gear "lpd8"` 経由で自動接続。物理 CoreMIDI 直読みは行わない）

## Usage

### 1. macOS ライブ試奏ウィンドウの起動（EDR HDR + `lnx` LPD8 mk2 連携）

```bash
cargo run --release -p dark-night
```

`lnx-server` が稼働しており `lpd8` が空いている場合、自動的に `DarkNight`（`client_id = "dark-night"`）へ割り当てられ、ウィンドウタイトルが `[LPD8:lnx]` に切り替わって実機パッドの RGB LED が点灯する（他アプリが `lpd8` を使用中の場合は勝手に奪わず待機するため、`lnx creare` から切り替えられる）。

#### 実機 LPD8 mk2 / キーボード対応表

| LPD8 操作子 | キーボード | 効果 |
|---|---|---|
| 上段 4 パッド (`P1`〜`P4`) | `1` / `2` / `3` / `4` | カメラ切替（`wide` / `low-grid` / `silhouette` / `closeup`） |
| 下段 `P5` | `B` | 即時暗転（Blackout）トグル（点灯色：クリムゾン） |
| 下段 `P6` | `Space` または `F` | モメンタリ HDR 閃光（Flash）トリガー |
| 下段 `P7` | — | Cue 送出トリガー |
| 下段 `P8` | `R` | 手動ノブ Override を時定数付きで滑らかに解除（Override 中アンバー点灯） |
| `K1` ノブ | `↑` / `↓` | 天井メイン 2 色の HDR 光量 |
| `K2` ノブ | `←` / `→` | 点灯するグリッドパネルの密度 |
| `K3` ノブ | `[` / `]` | アクセント 3 色の出現率と輝度 |
| `K4` ノブ | `-` / `=` | コンクリート床への天井映り込み（反射率・濡れ感） |
| `K5` ノブ | `,` / `.` | 色温度シフト（暖色 ⇔ 寒色） |
| `K6` / `K7` / `K8` ノブ | — | カメラ周回速度 / バンド共鳴感度 / マスターディマー |
| — | `Esc` | ウィンドウを終了（LPD8 LED を消灯して `lnx` セッションを切断） |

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
