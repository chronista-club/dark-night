# 09. Mac App Store / visionOS App Store (TestFlight) 配布レーン開通

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 08 (`docs/spec/08-visionos-immersive-space.md`), `mem_1ChjK5XawJnDTwUYUY7sL2`, `mem_1ChjKXzbsZ1NnAaL8aZgZd`, `mem_1Chjho5bz5Lw5BBXeUcwA3`, `mem_1Chjis8nhMCMr5aayi9WHm`, `mem_1ChkFvTKrvDQuqoTk7D3yM`
> **対象**: `crates/night-rhi/src/{lib,slang,metal}.rs`, `crates/dark-night/src/{lib,bundle_paths,lnx_bridge,main}.rs`, `scripts/{build-app.sh,build-visionos-rust.sh,build-visionos-testflight.sh,make-appicon.swift,DarkNight.entitlements,DarkNight-MAS.entitlements}`, `visionos/{project.yml,ExportOptions-visionOS-AppStore.plist}`

## Abstract

`DarkNight` を **Mac App Store** および **visionOS App Store** の単一 Universal App 枠（共通 Bundle ID: `tech.anycreative.darknight`）として **TestFlight / Store 配信**へ乗せるための配布レーン（Step 1）を構築する。
日常の高速開発ループ（`cargo run` および `scripts/build-app.sh --reinstall`）を一切損なわないまま、**App Sandbox** 下でも外部 CLI（`slangc` 等）に依存せず単体完結で起動・描画・キャプチャ保存・`lnx` / `floor-burst` 接続できるバンドル構造と、Mac / visionOS 両対応の公式アプリアイコン・アーカイブスクリプトを整備する。

## Motivation

1. **年末の審査ホリデー渋滞回避と App Sandbox 実機検証の前倒し**:
   - 2026 年内の 4 プロダクト（`Ladyland` / `lnx` / `DarkNight` / `FloorBurst`）同時 App Store 展開およびリリース後の **The Melbourne Exchange** 登録に向け、最もつまずきやすい App Sandbox 制約・バンドルパス解決・アイコン要件・署名構成を先行開通させる。
2. **外部開発ツール無しで完結する `.app` バンドル実行**:
   - 従来の macOS 実装は起動時に外部 `slangc` サブプロセスを呼び出し、カレントディレクトリ相対で `clubs/`・`shaders/`・`patterns/`・`stories/` を参照していたため、Finder / TestFlight から App Sandbox 内で起動すると即座に失敗する構造だった。これをビルド時事前 MSL 変換＋バンドル内リソース自動解決へ昇華させる。
3. **日常のローカル開発体験との完全両立**:
   - `cargo run` 時はライブ `.slang` 編集がそのまま反映され、`scripts/build-app.sh --reinstall` では手元の Mac で素早く `.app` を差し替えられ、`--sandbox` / `--mas` / `--testflight` 指定時のみ厳格な Store 向けパッケージングが走る二刀流構成とする。

## Scope

### In Scope
- **`night-rhi` 事前コンパイル済み `.msl` シェーダ読み込み**:
  - `.slang` と並置または単独配置された `.msl` ファイルを外部プロセス起動なしで直接読み込む機能（`.slang` のみが存在する開発時は従来通り `slangc` を呼ぶ）。
- **`dark-night` バンドルリソース解決 ＆ Sandbox 書き込み退避 (`bundle_paths`)**:
  - 実行バイナリが `<App>.app/Contents/MacOS/dark-night` にある場合、未指定の既定相対パス（`clubs/bunker.kdl`, `shaders`, `patterns`, `stories/bunker_session.kdl`）を `Contents/Resources/` 配下へ自動解決。
  - 既定のライブキャプチャ出力先（`stories/captured_latest.kdl`）は署名済み読取専用の `Contents/Resources/` ではなく、書き込み可能な `$HOME/Library/Application Support/DarkNight/stories/captured_latest.kdl`（App Sandbox 有効時はコンテナ内の `Application Support`）へ自動退避。
- **`lnx` エンドポイントの App Group 対応探索 (`lnx_bridge`)**:
  - `LNX_ENDPOINT_PATH` 環境変数 → Team `3EQKG4B352` 共有 App Group コンテナ（`~/Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/{endpoint.json,server/endpoint.json}`）→ 既定パス（`$HOME/Library/Application Support/tech.anycreative.lnx-server/endpoint.json`）の優先順で探索。
- **Mac `.app` バンドル ＆ MAS / TestFlight パイプライン**:
  - `scripts/make-appicon.swift` による `DarkNight` ブランドアイコン生成（Mac `AppIcon.icns` + visionOS 3層 `AppIcon.solidimagestack`）。
  - `scripts/DarkNight.entitlements` および `scripts/DarkNight-MAS.entitlements`（`app-sandbox`, `network.client`, `network.server`, `files.user-selected.read-write`, `application-groups: ["3EQKG4B352.tech.anycreative.lnx"]`、MAS 版はさらに `application-identifier` / `team-identifier` を付与）。
  - `scripts/build-app.sh`（既定ビルド / `--install` / `--run` / `--reinstall` / `--dist` / `--sandbox` / `--mas` / `--testflight`）。
- **visionOS App Store / TestFlight パイプライン**:
  - `visionos/project.yml` への `Assets.xcassets`（3層 `AppIcon.solidimagestack`）、`LSApplicationCategoryType`（`public.app-category.music`）、`ITSAppUsesNonExemptEncryption: false` 追加。
  - `scripts/build-visionos-testflight.sh` + `visionos/ExportOptions-visionOS-AppStore.plist` による Release アーカイブ・エクスポート・TestFlight アップロード導線。

### Out of Scope
- Sparkle の導入・除外制御（`DarkNight` は当初から Sparkle 非依存のため不要）
- Apple Developer Portal 上での新規 App ID 作成・証明書発行操作そのもの（スクリプト側で事前検査と案内メッセージを出力）
- `--record`（外部 `ffmpeg` パイプ書き出し）の Mac App Store 版での提供（開発 CLI / Developer ID 版専用機能とし、Store 版のライブ演奏・PNG フレーム書き出し・KDL キャプチャには外部バイナリを一切要しない）

## Requirements

### REQ-MAS-001: 外部 `slangc` 非依存の事前コンパイル `.msl` シェーダロード
**Acceptance Criteria:**
- [x] `.msl` ファイルが存在し対応する `.slang` が存在しない（または `.msl` の更新時刻が `.slang` 以上である）場合、`slangc` サブプロセスを一切起動せずに `.msl` 文字列を返し、`MetalBunkerRenderer` を初期化できる。
- [x] `.slang` のみが存在する開発環境、または `.slang` が `.msl` より新しく編集された場合は、`slangc` コンパイルを実行する。

### REQ-MAS-002: `.app` バンドルリソース解決と Sandbox コンテナ書き込み退避
**Acceptance Criteria:**
- [x] 実行ファイルパスが `.../DarkNight.app/Contents/MacOS/dark-night` であり CLI 引数が既定値のとき、カレントディレクトリが `/` 等であっても `Contents/Resources/{clubs,shaders,patterns,stories}` を解決する。
- [x] 上記バンドル実行時、既定の `capture_out` は読取専用の `Contents/Resources` ではなく `$HOME/Library/Application Support/DarkNight/stories/captured_latest.kdl` に解決される（ユーザーが明示的に `--capture-out` を指定した場合はその指定を尊重する）。

### REQ-MAS-003: `lnx` エンドポイント候補の App Sandbox / App Group 順序解決
**Acceptance Criteria:**
- [x] `resolve_lnx_endpoint_candidates` が `LNX_ENDPOINT_PATH`、共有 Group Container（`3EQKG4B352.tech.anycreative.lnx/endpoint.json`、Sandbox コンテナ内 `$HOME` からも親 `Group Containers` を導出）、および標準 `$HOME/Library/Application Support/tech.anycreative.lnx-server/endpoint.json` を正しい優先順で列挙する。

### REQ-MAS-004: Mac `.app`（App Sandbox ON）および visionOS アーカイブの実機ビルド検証
**Acceptance Criteria:**
- [x] `scripts/build-app.sh --sandbox` で生成された `dist/DarkNight.app` が `codesign --verify --deep --strict` を通過し、App Sandbox コンテナ内で Metal GPU フレーム描画に成功する。
- [x] `scripts/build-visionos-rust.sh` と `xcodebuild` により、3層 `AppIcon.solidimagestack` を含む `DarkNightVision` Release ビルド・アーカイブ構成がエラーなく通る。

## Status log

- 2026-12-06: 初版作成（`mem_1ChjK5XawJnDTwUYUY7sL2` / `mem_1ChjKXzbsZ1NnAaL8aZgZd`）。
- 2026-12-06: Bundle ID を運営法人 `ANYCREATIVE, K.K.` (`3EQKG4B352`) 統一規則に合わせ `tech.anycreative.darknight` / `tech.anycreative.darknight.vision` へ更新（`mem_1Chjho5bz5Lw5BBXeUcwA3`）。
- 2026-12-06: 1 プロダクト = 1 App Store Connect 枠同居の裁定により、macOS / visionOS とも単一 Bundle ID `tech.anycreative.darknight` へ統一（`mem_1Chjis8nhMCMr5aayi9WHm`）。
- 2026-12-06: `lnx v0.4.0` 正式タグ追従、App Store Connect App ID `6843615114`（ストア登録名 `DarkNight for Mac`、本体表示名 `DarkNight`）への `asc builds upload` 連携を追加（`mem_1ChkFvTKrvDQuqoTk7D3yM`）。
