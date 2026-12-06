# 03. App Store / TestFlight 配布ガイド（macOS & visionOS）

`DarkNight` をローカル `.app` バンドル、**App Sandbox** 検証環境、および **Mac App Store / visionOS App Store（TestFlight）** へビルド・配布する手順です。

## Overview

| ターゲット | Bundle ID | スクリプト | 出力物 |
|---|---|---|---|
| macOS（ローカル高速開発） | `tech.anycreative.darknight` | `scripts/build-app.sh [--reinstall]` | `dist/DarkNight.app`（非 Sandbox） |
| macOS（App Sandbox 検証） | `tech.anycreative.darknight` | `scripts/build-app.sh --sandbox` | `dist/DarkNight.app`（App Sandbox ON） |
| macOS（Mac App Store / TestFlight） | `tech.anycreative.darknight` | `scripts/build-app.sh --mas [--testflight]` | `dist/DarkNight-<ver>-b<n>.pkg` |
| macOS（Developer ID 公証配布） | `tech.anycreative.darknight` | `scripts/build-app.sh --dist` | `dist/DarkNight-<ver>.dmg` |
| visionOS（App Store / TestFlight） | `tech.anycreative.darknight` | `scripts/build-visionos-testflight.sh [--upload]` | `dist/visionos/DarkNightVision.xcarchive` / `.ipa` |

## Prerequisites（初回のみ）

1. **Team**: `ANYCREATIVE, K.K.`（Team ID: `3EQKG4B352`、旧 Developer ID 証明書上の表記のみ `Anycreative Inc.`）で Xcode にサインイン済みであること。
2. **TestFlight / App Store 配布用の証明書**（Xcode → Settings → Accounts → Manage Certificates）:
   - `Apple Distribution`（macOS / visionOS 共通のアプリ本体署名）
   - `Mac Installer Distribution`（macOS `.pkg` インストーラ署名）
3. **App Store Connect App レコード（1 枠同居 Universal App）**:
   - Bundle ID: `tech.anycreative.darknight`（1 つの App 枠に **macOS** と **visionOS** の両プラットフォームを追加）
4. **CLI 自動アップロードを使う場合（任意）**:
   - `~/.appstoreconnect/private_keys/AuthKey_<KEY_ID>.p8` を配置し、`ASC_API_KEY_ID` と `ASC_API_ISSUER_ID` を環境変数で渡す（未設定でも Xcode Organizer または Apple **Transporter** アプリへ `.pkg` / `.ipa` をドラッグ＆ドロップして提出可能）。

## Usage

### 1. macOS 日常開発ループ & App Sandbox 実機テスト

```bash
# 日常のビルド → /Applications 差し替え → 起動（非 Sandbox）
./scripts/build-app.sh --reinstall

# App Sandbox ON でビルドし、コンテナ内での Metal 描画を検証
./scripts/build-app.sh --sandbox
./dist/DarkNight.app/Contents/MacOS/dark-night --check
```

`DarkNight.app` バンドル内にはビルド時に `slangc` で事前変換された `Contents/Resources/shaders/*.msl` が同梱されるため、配布先の Mac に `slangc` が無くても外部プロセス起動ゼロで動作します。また `[G]` キーによるライブキャプチャは自動的に `~/Library/Containers/tech.anycreative.darknight/Data/Library/Application Support/DarkNight/stories/captured_latest.kdl`（非 Sandbox 時は `~/Library/Application Support/DarkNight/...`）へ保存されます。

### 2. Mac App Store / TestFlight パッケージ生成・提出

```bash
# 署名付き .pkg を生成
DARK_NIGHT_PROVISION_PROFILE=/path/to/DarkNight_Mac_App_Store.provisionprofile \
  ./scripts/build-app.sh --mas

# API キーで TestFlight へ直接アップロードする場合
ASC_API_KEY_ID=<KeyID> ASC_API_ISSUER_ID=<IssuerID> \
  DARK_NIGHT_PROVISION_PROFILE=/path/to/DarkNight_Mac_App_Store.provisionprofile \
  ./scripts/build-app.sh --testflight
```

### 3. visionOS App Store / TestFlight アーカイブ・提出

```bash
# Slang MSL + 3層 AppIcon.solidimagestack + libnight_ffi.a + Archive + IPA 書き出し
./scripts/build-visionos-testflight.sh

# API キーで TestFlight へ直接アップロードする場合
ASC_API_KEY_ID=<KeyID> ASC_API_ISSUER_ID=<IssuerID> \
  ./scripts/build-visionos-testflight.sh --upload
```

## Troubleshooting

- **App Sandbox 環境で `lnx`（LPD8）に繋がらない**:
  - `DarkNight` と `lnx-server` の両方が App Sandbox で動く場合、共有 App Group `3EQKG4B352.tech.anycreative.lnx`（`~/Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/endpoint.json`）が必要です。ローカル検証で任意のパスを読ませる場合は `LNX_ENDPOINT_PATH` 環境変数を指定してください。
- **visionOS アイコンの透過エラー**:
  - `scripts/make-appicon.swift` は `Back` レイヤを Alpha なしの不透明 RGB 1024×1024 PNG として自動生成します。手動で差し替える場合も `Back` レイヤに透過を含めないでください。
