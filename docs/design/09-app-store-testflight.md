# 09. Mac App Store / visionOS App Store (TestFlight) バンドル・App Sandbox 設計

> **Status**: Active
> **Related**: spec 09 (`docs/spec/09-app-store-testflight.md`), `mem_1ChjK5XawJnDTwUYUY7sL2`, `mem_1ChjKXzbsZ1NnAaL8aZgZd`, `mem_1ChjKYJVQUqrVtdciHBg8h`, `mem_1Chjho5bz5Lw5BBXeUcwA3`, `mem_1Chjis8nhMCMr5aayi9WHm`, `mem_1ChkFvTKrvDQuqoTk7D3yM`
> **対象**: `crates/night-rhi/src/{lib,slang,metal}.rs`, `crates/dark-night/src/{lib,bundle_paths,lnx_bridge,main}.rs`, `scripts/`, `visionos/`

## Abstract

`DarkNight` の単一コードベースから **(A) ローカル開発 CLI / `.app` (`--reinstall`)**、**(B) Developer ID 公証配布 (`--dist`)**、**(C) Mac App Store / TestFlight (`--mas` / `--testflight`)**、**(D) visionOS App Store / TestFlight (`build-visionos-testflight.sh`)** の 4 レーンを破綻なく出力するための設計を定める。
鍵となる設計判断は、I/O や OS 境界に依存する「バンドル経路解決」「シェーダ供給選択」「`lnx` エンドポイント探索」をすべて純粋関数（Calculations）として切り出し、単体テストで固定した上で薄い Action 層から呼ぶことである。

## Architecture

```mermaid
flowchart LR
    subgraph Sources["リポジトリ正本"]
        Slang["shaders/*.slang"]
        Assets["clubs/ patterns/ stories/"]
        RustMac["crates/dark-night (macOS)"]
        RustFFI["crates/night-ffi (visionOS)"]
        IconGen["scripts/make-appicon.swift"]
        VpIcon["assets/app-icon.png & .vp.kdl"]
    end

    subgraph MacPipeline["scripts/build-app.sh"]
        PreMSL["slangc -> Contents/Resources/shaders/*.msl"]
        Icns["iconutil -> AppIcon.icns"]
        MacApp["dist/DarkNight.app<br/>(tech.anycreative.darknight)"]
        Pkg["productbuild -> DarkNight.pkg<br/>(--mas / --testflight)"]
    end

    subgraph VisionPipeline["scripts/build-visionos-testflight.sh"]
        SwiftMSL["GeneratedShaders.swift"]
        SolidStack["Assets.xcassets/AppIcon.solidimagestack<br/>(Back / Middle / Front 1024px)"]
        XcArchive["DarkNightVision.xcarchive<br/>(tech.anycreative.darknight)"]
        Ipa["xcodebuild -exportArchive<br/>-> App Store Connect / TestFlight"]
    end

    Slang --> PreMSL --> MacApp
    Assets --> MacApp
    RustMac --> MacApp
    IconGen --> Icns --> MacApp
    IconGen --> VpIcon
    MacApp --> Pkg

    Slang --> SwiftMSL --> XcArchive
    RustFFI --> XcArchive
    IconGen --> SolidStack --> XcArchive
    XcArchive --> Ipa
```

## Data Model & Pure Calculations

### 1. シェーダ MSL 供給戦略 (`crates/night-rhi/src/slang.rs`)
`load_or_compile_msl(slang_path: &Path) -> Result<String, RhiError>`:
- 対応する事前コンパイルパス `msl_path = slang_path.with_extension("msl")` を導出する。
- 判定規則:
  1. `msl_path` が存在し、`slang_path` が存在しない場合 → `std::fs::read_to_string(&msl_path)` を返す（Store / `.app` バンドル標準経路。外部プロセス起動ゼロ）。
  2. `msl_path` と `slang_path` の両方が存在し、`msl_mtime >= slang_mtime` の場合 → `std::fs::read_to_string(&msl_path)` を返す。
  3. それ以外（リポジトリ直下での `cargo run` や `.slang` 編集直後） → `compile_slang_file(slang_path, ShaderTarget::Msl)` で `slangc` を実行する。

### 2. `.app` バンドル経路解決と Sandbox 退避 (`crates/dark-night/src/bundle_paths.rs`)
実行バイナリパス `exe_path` が `<Bundle>.app/Contents/MacOS/<bin>` 構造を持ち、隣接する `<Bundle>.app/Contents/Resources` ディレクトリが存在する場合に「バンドル実行モード」と判定する関数 `bundle_resources_dir_from_exe(exe_path: &Path) -> Option<PathBuf>` を定義する。

バンドル実行モードかつ CLI 引数が未指定（既定値）の場合のみ、カレントディレクトリの `stat` を行わず（TCC プロンプトや Sandbox 外参照を避けるため）直接以下のように解決する（明示フラグ指定時は常にユーザー指定パスを優先）：
- 読取リソース（`clubs/bunker.kdl`, `shaders`, `patterns`, `stories/bunker_session.kdl`）:
  - `<Resources>/<rel_path>` へ直接解決する。
- ライブキャプチャ出力先（既定 `stories/captured_latest.kdl`）:
  - 署名済み `.app` 内への書き込みは `EROFS` / Code Signature 破壊 / Sandbox 拒否を引き起こすため、`$HOME/Library/Application Support/DarkNight/stories/captured_latest.kdl` へ解決する（App Sandbox 有効時、macOS が `$HOME` を自動的に `~/Library/Containers/tech.anycreative.darknight/Data` へマッピングするため、追加権限なしで安全に永続保存できる）。

### 3. `lnx` エンドポイント探索順序 (`crates/dark-night/src/lnx_bridge.rs`)
macOS App Sandbox 有効時、`$HOME` は `~/Library/Containers/tech.anycreative.darknight/Data` となるため、`lnx-server` が非 Sandbox または別コンテナに書いた `endpoint.json` をそのままでは参照できない。
純粋関数 `resolve_lnx_endpoint_candidates(env_override: Option<&Path>, home_dir: Option<&Path>) -> Vec<PathBuf>` で以下の候補列を返し、`connect_lnx_from_paths` で先頭から順に JSON 読込＋実 QUIC 接続（`Client::connect`）を試行して最初に疎通成功したエンドポイントを採用する（古い残骸 `endpoint.json` で接続失敗した場合は後続候補へフォールスルーする）：
1. `LNX_ENDPOINT_PATH`（明示オーバーライド）
2. Group Container（`home_dir` が `.../Library/Containers/<id>/Data` なら `.../Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/{endpoint.json,server/endpoint.json}`、通常の `/Users/<name>` なら `~/Library/Group Containers/3EQKG4B352.tech.anycreative.lnx/{endpoint.json,server/endpoint.json}`）
3. 標準パス（`$HOME/Library/Application Support/tech.anycreative.lnx-server/endpoint.json`）

### 4. Entitlements と Info.plist のプラットフォーム境界

| 項目 | macOS (`DarkNight.app`) | visionOS (`DarkNightVision.app`) |
|---|---|---|
| Bundle ID | `tech.anycreative.darknight` | `tech.anycreative.darknight`（同一 App 枠に macOS + visionOS 同居） |
| Team ID | `3EQKG4B352` (`ANYCREATIVE, K.K.`) | `3EQKG4B352` (`ANYCREATIVE, K.K.`) |
| App Sandbox | `DarkNight.entitlements` (`--sandbox`) / `DarkNight-MAS.entitlements` (`--mas`): `app-sandbox`, `network.client`, `network.server`, `files.user-selected.read-write`, `application-groups` (`3EQKG4B352.tech.anycreative.lnx`) | OS カーネル常時強制（macOS 用 `com.apple.security.*` は付与しない） |
| App Icon | `AppIcon.icns` (`iconutil`) | `Assets.xcassets/AppIcon.solidimagestack` (3層 1024×1024 PNG) |
| Category | `public.app-category.music` | `public.app-category.music` |
| Encryption Key | `ITSAppUsesNonExemptEncryption = false`（標準 TLS 1.3 ローカル制御通信のみ） | `ITSAppUsesNonExemptEncryption = false`（暗号コード非リンク・平文 UDP のみ） |
| Luau VM | `mlua` (`luau` インタプリタ・JIT 無効・同梱スクリプトのみ) | 同左（Guideline 2.5.2 完全適合） |

## やってはいけない（地雷と制約）

- **visionOS ターゲットに macOS 用 `com.apple.security.app-sandbox` entitlement を付けてはいけない**:
  - visionOS / iOS の Provisioning Profile には `com.apple.security.*` キーが存在しないため、付けると実機・App Store 署名時に `Provisioning profile doesn't include the com.apple.security.app-sandbox entitlement` でビルドが失敗する。
- **Developer ID / ローカル `--sandbox` 署名（`embedded.provisionprofile` 無し）に `com.apple.application-identifier` を付けてはいけない**:
  - macOS 26 の AMFI は、`embedded.provisionprofile` が無いバイナリに `com.apple.application-identifier` が付与されていると起動時にプロセスを強制終了する。`application-identifier` / `team-identifier` は `embedded.provisionprofile` を必須とする `--mas` 専用（`scripts/DarkNight-MAS.entitlements`）に分離する。
- **visionOS `xcrun altool` に `--type xros` を渡してはいけない**:
  - Xcode SDK 名は `xros` だが、`altool --upload-package` の `--type` 列挙値は `{macos | ios | appletvos | visionos}` であるため `--type visionos` を指定する。
- **visionOS `AppIcon.solidimagestack` の `Back` レイヤに透過ピクセルを残してはいけない**:
  - App Store Connect（`actool` / Asset Validation）は `Back` レイヤが不透明（Alpha なし RGB または全ピクセル Alpha=1.0）であることを要求する。`make-appicon.swift` では `Back` を `CGImageAlphaInfo.noneSkipLast`（不透明 RGB）で書き出す。
- **署名済み `.app/Contents/Resources` 内に実行時ファイルを書き出してはいけない**:
  - `StoryRecorder` の出力先（`[G]` キー）をバンドル内に解決すると Sandbox 拒否または署名破損を招く。必ずコンテナ内の `Application Support` またはユーザー指定パスへ逃がす。
- **日常の `--reinstall` ビルドで無条件に Sandbox コンテナへ閉じ込めてはいけない**:
  - `lnx-server` 側がまだ Group Container 対応前のローカル開発中、`DarkNight.app` だけ Sandbox 化すると `~/Library/Application Support/tech.anycreative.lnx-server/endpoint.json` が読めなくなる。ローカル既定ビルドは非 Sandbox とし、`--sandbox` / `--mas` / `--testflight` で明示的に Sandbox 化する（`mem_1ChjK5XawJnDTwUYUY7sL2` 裁定 1 準拠）。
- **`--mas` / `--testflight` バンドルの `Contents/MacOS/` に GUI から未使用の補助実行バイナリ（`dark-night-cli`）を混入させてはいけない**:
  - `com.apple.security.inherit` を持たない補助 Mach-O バイナリを `Contents/MacOS/` に同梱して `MAS_ENTITLEMENTS` で署名すると App Store Connect のバイナリ検証（`ITMS-90259` / `ITMS-90296`）で拒否される原因になる。`MAS=1` 時は `Contents/MacOS/dark-night` 単一バイナリのみをパッケージし、`--install` / `--reinstall` / `--dist` との併用も引数検査で即座に拒否（`exit 2`）する。
- **`scripts/build-visionos-rust.sh` で `cargo +nightly` 引数記法に依存してはいけない**:
  - `mise`（`mbx` cargo ラッパ）環境では子プロセス `cargo metadata` 実行時に先頭 `+nightly` 引数が剥がれて `-Z build-std` が `stable` で失敗するため、子プロセスへ確実に継承される環境変数 `RUSTUP_TOOLCHAIN=nightly` を指定する。

## Status log

- 2026-12-06: 初版作成（`mem_1ChjKXzbsZ1NnAaL8aZgZd`）。
- 2026-12-06: Bundle ID を `tech.anycreative.darknight` / `tech.anycreative.darknight.vision`、Team 表記を `ANYCREATIVE, K.K. (3EQKG4B352)` に統一（`mem_1Chjho5bz5Lw5BBXeUcwA3`）。
- 2026-12-06: 1 App Store Connect 枠同居（Universal App）裁定により、visionOS 版も `tech.anycreative.darknight` に統一（`mem_1Chjis8nhMCMr5aayi9WHm`）。
- 2026-12-06: `lnx v0.4.0` 正式タグ追従（`server/endpoint.json` 候補追加）および App ID `6843615114` への `asc builds upload` 対応（`mem_1ChkFvTKrvDQuqoTk7D3yM`）。
- 2026-12-14: `scripts/make-appicon.swift repo-icon` によるフルブリード合成 Repo アイコン `assets/app-icon.png` 生成と Vantage Point マニフェスト `.vp.kdl`（`name "DarkNight"`）を追加（`mem_1Ci11E57CGBZst5988BoQ4`）。
- 2027-01-02: `--mas` / `--testflight` 単一実行バイナリ化（`dark-night-cli` 非同梱・競合フラグ `exit 2` 拒否）、`build-visionos-rust.sh` の `RUSTUP_TOOLCHAIN=nightly` 継承化、および `Field Synthesizer — Spatial Performance Instrument` 定義反映（`mem_1CidkSbeDsgWfrrZej15xB`, `mem_1CideU52a2ENKrXMD23Y8D`）。
