# 01. Getting Started — DarkNight 開発・検証ガイド

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), design 01 (`docs/design/01-architecture.md`)
> **対象**: `Cargo.toml`, `clubs/bunker.kdl`, `crates/dark-night`

## Overview

`DarkNight`（`dark-night`）の Rust Workspace のビルド・テスト、および初期空間 Blueprint `clubs/bunker.kdl` の検証手順を示す。

## Prerequisites

- Rust `1.85+`（`edition = "2024"` 対応ツールチェーン）

## Usage

### 1. Blueprint と初期 Render Graph の検証実行

リポジトリルートで以下を実行すると、`clubs/bunker.kdl` をパースし、初期フレーム評価および 4 パス構成の HDR Render Graph コンパイル結果を検証・表示する：

```bash
cargo run -p dark-night -- --club clubs/bunker.kdl
```

### 2. テストと静的解析の実行

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Troubleshooting

- **`missing root 'club' node in blueprint` エラーが出る場合**: 指定した `.kdl` ファイルの最上位に `club "<name>" { ... }` ノードが存在するか確認する。
