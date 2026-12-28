# 01. Getting Started — DarkNight 起動・ライブ試奏・検証ガイド

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 02 (`docs/spec/02-bunker-metal-renderer.md`), spec 03 (`docs/spec/03-lnx-lpd8-bridge.md`), spec 04 (`docs/spec/04-floor-burst-resonance.md`), spec 05 (`docs/spec/05-luau-script-patterns.md`), spec 06 (`docs/spec/06-story-and-capture.md`), spec 07 (`docs/spec/07-shader-fx-and-video-export.md`), spec 10 (`docs/spec/10-standalone-demo-and-i18n.md`), spec 11 (`docs/spec/11-club-field-resonance.md`), spec 12 (`docs/spec/12-shin-main-window-and-stages.md`), spec 13 (`docs/spec/13-minilab-gear-vm.md`)
> **対象**: `Cargo.toml`, `clubs/bunker.kdl`, `shaders/`, `crates/dark-night`, `macos/`

## Overview

`DarkNight`（`dark-night`）の macOS 生 Metal（EDR HDR 対応）ライブ試奏ウィンドウの起動方法、キーボード操作、オフスクリーン PNG レンダリング、およびテスト手順を示す。

## Prerequisites

- macOS（Apple Silicon Metal 対応 GPU）
- Rust `1.85+`（`edition = "2024"` 対応ツールチェーン）
- Khronos Slang CLI `slangc`（`PATH` 上、または環境変数 `SLANGC` でパス指定）
- （任意・実機コントローラ利用時）`lnx-server` 常駐環境 + **Arturia MiniLab mkII**（`lnx` の `gear "minilab"` 経由で自動接続）または **AKAI LPD8 mk2**（`gear "lpd8"` 経由。いずれも `Lnx/dark-night/<lease_token>/...` 仮想ポートと `SendMidi` のみを使用し、物理 CoreMIDI 直読みは一切行わない）
- （任意・バンド共鳴利用時）`floor-burst server`（既定 `127.0.0.1:7880`。未起動でも単体で動作し、起動すれば自動接続して `FloorBurst:LIVE` になる）
- （任意・Field 共鳴利用時）`club-field` の常駐 `fieldd`（既定 `[::1]:7879`、ホスト中の `~hq` 等を `presence.List` で自動検出。未起動でも単体で動作し、5 秒間隔で静かに再試行して、起動すれば自動で入場して `Field:~hq` になる）

## Usage

### 0. `DarkNight.app`（macOS シン・Main Window / `SwiftUI + CreoUI`）のビルド・起動

```bash
# ./dist/DarkNight.app をビルドし /Applications/DarkNight.app へ配置
./scripts/build-app.sh --install

# 起動中プロセスがあれば入れ替えて起動
./scripts/build-app.sh --reinstall

# Swift パッケージ単体テスト
swift test --package-path macos
```

- **静止起動と 5 動詞ステージ（`Compose / Play / Mix / Edit / Produce`）＋ 案β コンソール構成**:
  - `DarkNight.app` を開くと、**1stView = `Compose`** が **静止状態**（Story 自動再生 OFF・`Demo:124BPM` OFF）で立ち上がる。
  - **上部俯瞰エリア（配置A：3D Field ライブ投影 ＋ 112灯天井俯瞰）**: `Compose` 上部に **16:9 生 Metal EDR 3D Field ライブ投影ペイン**（左、ワンクリックで折りたたみ／`Play` フル画面へ展開可）と **112灯（14×8）天井リグ空間俯瞰マトリクス**（中）、アクティブパターン／カメラ 4 カット切替（右）が並び、`Play` と行き来しなくても床面反射・霧（`Mod`）・光のテンションベンド（`Pitch`）・カメラアングル・天井 112 枚の配光を同時に直視できる。
  - **中央作業エリア**: Principal 接続として常駐 `club-field`（既定 `[::1]:7879`、`presence.List` により手元 `~hq` 等へ自動追従）へ `ConnectedSlave` 入場し、Center 中央の **構図 X 直交 Node Flow キャンバス**（`Ceiling Grid` / `Floor & Fog` / `Pattern` / `Camera Rig` ──▶ `vision.{light,camera}` ──▶ `FIELD ~hq` ◀── `Ladyland` の `sound.*` 4 ステム）でリアルタイムに SSOT 状態を確認・操作できる。
  - **下部 `downEdge` ドック**: **Arturia MiniLab mkII (Black Edition 1:1 比率) メインコンソール** が配置され、実機のエンコーダ・パッド・ストリップ・25鍵と画面 UI が双方向にリアルタイム連動する（カメラは `vision.camera`、`Ceiling`（送出時 `Pitch` テンション倍率反映、受信 `DarkNight` ピア側はノブ上限 `0.25..4.75` クランプ）/ `Density` / `Accent` / `Floor`（`Mod`・25鍵アクセント含む）× `MasterDimmer` と `Blackout` / `Release` は `vision.light`、Cue は `.cue` へ双方向配信され、`Kelvin` / `Orbit` / `Resonance`・Luau パターン選択・Flash はローカル空間エンジン／3D Field 投影／112灯俯瞰と実機 16 パッド LED へ即時同期。ヘッダのピアノ鍵盤ボタンで **「25鍵フル表示 ⇔ 25鍵を畳んだスリム Deck」**、シェブロンでドック全体の最小化をワンクリック切替可能）。
  - 左 `CURail` から **`Play`**（生 Metal EDR フルステージ即興演奏・破壊的編集ロック ON）、**`Mix`**（8ch 調光フェーダー卓）、**`Edit`**（Luau パターン＆Story 試運転＋`Demo:124BPM` テスト信号トグル）、**`Produce`**（1080p PNG スチル撮影・EDR ヘッドルーム監査・Apple Vision Pro `DNVP` 送出）を切り替えられる。

### 1. Rust CLI ライブ試奏ウィンドウ・ヘッドレス書き出し（`crates/dark-night`）

```bash
# 既定（clubs/bunker.kdl + lnx 自動接続 + floor-burst 127.0.0.1:7880 自動接続）
cargo run --release -p dark-night

# 接続先 floor-burst アドレスを指定する場合 / オフライン単体モードを明示する場合
cargo run --release -p dark-night -- --burst 127.0.0.1:7880
cargo run --release -p dark-night -- --no-burst

# 初期 Luau パターン名（部分一致可）またはカスタムパターンフォルダを指定して起動する場合
cargo run --release -p dark-night -- --pattern tunnel_chase
cargo run --release -p dark-night -- --patterns-dir ./patterns

# Story シーケンス（stories/bunker_session.kdl）を起動と同時に自動再生する場合
cargo run --release -p dark-night -- --story stories/bunker_session.kdl --autoplay

# club-field の入場先 Field / エンドポイントを明示固定する場合 / 入場しない場合
cargo run --release -p dark-night -- --field '~hq' --field-addr '[::1]:7879'
cargo run --release -p dark-night -- --field '@anycreative~anycreative-hq'
cargo run --release -p dark-night -- --no-field

# スタンドアロン・デモ演奏モードの明示切替 / 表示言語指定（en [既定] / ja / de）
cargo run --release -p dark-night -- --demo --lang en
cargo run --release -p dark-night -- --no-demo --lang ja
```

- **Rust CLI 単体ウィンドウのデモ共鳴（`124 BPM`）＆明示 Story 自動再生**: `cargo run -p dark-night` の開発用 CLI ウィンドウでは、外部共鳴が未接続のとき `preferences.kdl` の設定に応じて内蔵 `124 BPM` デモ共鳴（`Demo:124BPM` / `デモ:124BPM`）を利用でき、`--autoplay` を指定した場合のみ Story が起動時から再生される（`DarkNight.app` バンドルは §0 の通り静止状態の `Compose` で起動する）。`floor-burst` や `club-field` の音楽信号が届いた瞬間、自動的にライブ共鳴へ優先移行する。
- **3言語ライブ切替（`English` [Default: `en`] / `日本語` [`ja`] / `Deutsch` [`de`]）**: 初回起動時の既定言語は常に英語（`en`）であり、`L` キーを押すたびに再起動なしで `en -> ja -> de -> en` と HUD 表記が切り替わる。選択した言語とデモ設定は `~/Library/Application Support/DarkNight/preferences.kdl` に自動保存される。

- **Luau パターン再生 ＆ 無停止ホットリロード**: `patterns/*.luau` をエディタや AI エージェントで書き換えて保存すると、`DarkNight` を再ビルドせずに即座に天井 112 枚マトリクスの動き・床面反射・モノリス挙動・LPD8 パッド色が切り替わる（`Tab` / `Shift+Tab` で再生パターンを切り替え可能）。
- **`story.kdl` 自動進行 ＆ LPD8 ライブキャプチャ**: `P` キーで Story（既定 `stories/bunker_session.kdl`）を再生するとパターン・カメラ・ノブカーブが自動展開し、その上からいつでも LPD8 で Partial Override（`P8` で復帰）できる。`G` キーで手弾き演奏のキャプチャ録音を開始・停止すると `stories/captured_latest.kdl` に保存され、そのまま `P` キーでループ再生できる。

- **`lnx` 連携**: `lnx-server` が稼働しており `lpd8` が空いている場合、自動的に `DarkNight`（`client_id = "dark-night"`）へ割り当てられ、HUD バッジが `LPD8:MIDI` となって実機パッドの RGB LED が点灯する。
- **`floor-burst` 共鳴**: `floor-burst` に接続すると HUD バッジが `FloorBurst:LIVE` となり、`Ladyland` や `floor-burst feed` から流れる音の `.energy` / `.pulse` / `.cue` に天井グリッドと床面反射が実時間 `TimeUs` で共鳴する（二重再生防止のため `DarkNight` 自身はスピーカー出力を行わない）。

- **`club-field` 共鳴（`FieldSlave`・統一 SSOT スキーマ・`presence.List` 自動追従）**: 常駐 `fieldd` が開いている手元 Field（`presence.List` で `~hq` 等を自動選択、`List` 未対応時のみ `~hq` フォールバック）に入ると、`Ladyland` が置く 4 パートステム `sound.{guitar,bass,drums,kbd}`・`.pulse`・`.cue` にバンカーが共鳴し、`DarkNight` の空間状態 `vision.camera`（`wide` / `crowd` / `stage` / `orbit`）・`vision.light`（`ceiling` / `floor` / `blackout` / `released` / `density` / `accent_mix`）・`.cue` が同じ Field に双方向同期される。`Lnx Create`（Mac / iPad / iPhone）から `vision.camera` や `vision.light`・`.cue` が `Set` されたときも `DarkNight` 側が即座に追従する。音源の優先順は `FloorBurst:LIVE` ＞ `Field:~hq` ＞ `Demo:124BPM` ＞ 無音待機。Field に入っていても `Ladyland` がまだ何も置いていない（空 Field）ときは `Field:~hq+Demo:124BPM` と表示され、デモ共鳴が鳴る。入場時に Field に残っている古い `.cue` では光らない。

#### `club-field` 接続設定

| 設定 | CLI | 環境変数 | 既定 |
|---|---|---|---|
| エンドポイント | `--field-addr <SOCKET_ADDR>` | `DARK_NIGHT_FIELD_ADDR` | `[::1]:7879` |
| 入場先 Field | `--field <TARGET>` | `DARK_NIGHT_FIELD_TARGET` | `presence.List` 自動追従（例 `~hq`、`List` 未対応時 `~hq`） |
| 認可トークン | `--field-token <JWT>` | `DARK_NIGHT_FIELD_TOKEN` / `CLUB_FIELD_JOIN_TOKEN` | 無し（手元 loopback 開発用） |
| 無効化 | `--no-field` | `DARK_NIGHT_FIELD=0` | 有効 |

- 優先順位は CLI ＞ 環境変数 ＞ `presence.List` 自動追従。環境変数の値が不正なときは `[field]` の警告を 1 行出して自動追従に戻す（CLI の不正値は起動エラー）。
- `<TARGET>` は `~<name>`（手元の省略形、持ち主なし）か `@<owner>~<name>`（名義付き）の 2 形（全角チルダ `〜` / `～` も受け付け、正規表記は半角 `~`）。`#` は Chronista Hub の Room の記号であるため拒否し、`@local` のような予約語も無い。シェルでは `~` がホームディレクトリ展開されないよう `'~hq'` とクォートする。

#### `Ladyland ⇄ club-field ⇄ DarkNight` セッション手順（VP Chains / CLI）

Vantage Point の R-Peek Chains（または `vp chain run`）から、ワンショット（VP 常時描画負荷ゼロ）でローカル常駐 `club-field` (`[::1]:7879`) を起動・状態確認・停止・完全撤去できる（3 兄弟 `club-field` / `ladyland` / `dark-night` 共通 `slot = "club-field"`）：

```bash
# VP Chains からバックグラウンド常駐起動 / 状態確認 / 一時停止 / 完全撤去
vp chain run field:up
vp chain run field:ps
vp chain run field:down
vp chain run field:remove

# （直接 CLI を使う場合）
# 1. club-field をバックグラウンド常駐起動（既定で ~hq）
field up -d

# 2. Ladyland を起動（presence.List で ~hq に自動入場）
# 3. DarkNight を起動（presence.List で ~hq に自動入場）
cargo run --release -p dark-night

# 4. 様子を確かめる（任意）: 稼働状態 (ps) または slot 購読 (watch)
field ps
field watch
```

- HUD が `Field:~hq+Demo:124BPM` → `Field:~hq` に変われば `Ladyland` の 4 パートステム（`sound.guitar` / `sound.bass` / `sound.drums` / `sound.kbd`）や `.pulse` を受けている。
- `Ladyland` で再生すると `.pulse` の `story_beat` にテンポ位相が揃い、`.cue`（`drop` / `build` / `break` / `pulse`）で天井が反応する。
- `DarkNight` で `1`〜`4`（カメラ）・`C`（Cue）・`B`（Blackout）・`R`（Release）・`K1`〜`K4` を操作すると、`club-field` の `vision.camera` / `vision.light` / `.cue` が更新され、`Lnx Create` から `vision.camera` や `vision.light` を操作すると `DarkNight` 側のカメラ・照明もそのまま追従する。
- `floor-burst` も同時に立てている場合は `FloorBurst:LIVE` が最優先になる（`club-field` の送出は続く）。

#### 実機 Arturia MiniLab mkII / AKAI LPD8 mk2 / キーボード対応表

`lnx` で `minilab` が `dark-night` にリースされると、`DarkNight.app` 上部バーの機材ピルが緑点灯の **`MiniLab`** となり、Working Memory を非破壊プローブ（本体 Flash 書き込みゼロ）したうえで全 16 パッド（Bank 1 `1–8` / Bank 2 `9–16`）の 8 色 LED がリアルタイム点灯する。

| MiniLab mkII 操作子 | LPD8 操作子 | キーボード | 効果 |
|---|---|---|---|
| **Pad 1–4** (Bank `1-8`) | 上段 4 パッド (`P1`〜`P4`) | `1` / `2` / `3` / `4` | カメラ切替（`wide` / `crowd` / `stage` / `orbit`、`club-field` `vision.camera` 同期・選択中ホワイト点灯） |
| **Pad 5** (Bank `1-8`) | 下段 `P5` | `B` | 即時暗転（Blackout）トグル（暗転中レッド点灯） |
| **Pad 6** (Bank `1-8`) | 下段 `P6` | `Space` または `F` | モメンタリ HDR 閃光（Flash）トリガー |
| **Pad 7** (Bank `1-8`) | 下段 `P7` | `C` | バンド・観客へのアイコンタクト `.cue` 送出トリガー（シアン点灯） |
| **Pad 8** (Bank `1-8`) / **Enc 1 Push** | 下段 `P8` | `R` | Blackout と手動ノブ Override を時定数付きで滑らかに解除し共鳴へ戻す（Override 中イエロー点灯） |
| **Pad 9–16** (`Pad 1-8/9-16` 切替時) | — | `Tab` / `Shift+Tab` | 同梱 8 個の `.luau` パターンをダイレクト選択（選択中パターン＝グリーン点灯） |
| **Enc 9 Push** | — | `Tab` | 次の `.luau` パターンへステップ送り |
| **Enc 1..8**（上段 8 基、Relative / Absolute 自動吸収） | `K1`〜`K8` ノブ | `↑`/`↓`, `←`/`→`, `[`/`]`, `-`/`=`, `,`/`.` | 空間コア 8 軸（天井輝度 / 点灯密度 / アクセント混色 / 床面反射・霧 / 色温度 / カメラ周回 / 共鳴感度 / マスターディマー） |
| **Enc 9..16**（下段 8 基） | — | — | 空間コア 8 軸のファイン・トリム（Relative 設定時は上段の 1/3 ステップ微調整） |
| **Pitch** タッチストリップ（バネ復帰） | — | — | **光のテンション・ベンド**（上＝HDR ブラインダー増光スウェル＋氷青シフト ／ 下＝ダッキング減光＋深紅アンバー沈み、離すと元のノブ値を壊さず復帰） |
| **Mod** タッチストリップ（位置保持） | — | — | 床面反射・ボリューメトリック霧深度の連続ホールド |
| **25 鍵スリム鍵盤** (`Oct -` / `Oct +`) | — | — | 押鍵ベロシティと音高に応じた空間 HDR フラッシュ & アクセント色リアルタイム演奏（`Oct -2` でも ch 分離によりパッド誤発火ゼロ） |
| — | — | `P` / `Backspace` | `story.kdl` シーケンスの再生・一時停止 / 先頭（`0.0s`）へ頭出し |
| — | — | `G` | ライブキャプチャ録音 開始 / 停止（停止時に `stories/captured_latest.kdl` へ保存して即時ロード） |
| — | — | `D` | スタンドアロン `124 BPM` デモ共鳴パルス ON / OFF 切替（`preferences.kdl` に保存） |
| — | — | `L` | 表示言語の無再起動ライブ切替（`English [en]` → `日本語 [ja]` → `Deutsch [de]`） |
| — | — | マウス操作 | 左ドラッグ縦＝天井輝度 `K1`・横＝アクセント `K3`、スクロール＝密度 `K2`・色温度 `K5`、右クリック＝カメラ巡回 |
| — | — | `Esc` / `⌘Q` | 全パッド LED を消灯し、`lnx` リースとセッションを礼儀正しく解放して終了 |

### 2. オフスクリーン GPU PNG フレーム出力 ＆ 60fps MP4 サンプル動画書き出し

任意のカメラ・ツマミ設定で Metal GPU レンダリング結果を PNG 画像として保存、または `story.kdl` を固定 60fps で H.264 MP4 動画として書き出せる（動画書き出しには `PATH` 上の `ffmpeg` を使用）：

```bash
# 単一フレーム PNG 出力
cargo run -p dark-night -- --dump-frame /tmp/bunker.png --width 1920 --height 1080 --camera 1
cargo run -p dark-night -- --dump-frame /tmp/bunker-accents.png --main-intensity 0.06 --accent-mix 0.95 --floor-reflection 0.90

# 32秒ショーケースストーリー（真っ暗な開幕から徐々に覚醒する構成）を 60fps MP4 動画として書き出し
cargo run --release -p dark-night -- --story stories/showcase_32s.kdl --record recordings/showcase_32s.mp4 --fps 60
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
- **HUD に `Field:` が出ない場合**: `fieldd` が `[::1]:7879` で待ち受けているか、ホスト中の Field（`~hq` 等）が存在するかを確認する。未起動なら起動時に `[field] auto(presence.List) @ [::1]:7879 not reachable ...` が 1 行だけ出て、以後 5 秒ごとに静かに再試行している。`--no-field` / `DARK_NIGHT_FIELD=0` を付けていないかも確認する。
- **`missing root 'club' node in blueprint` エラーが出る場合**: 指定した `.kdl` ファイルの最上位に `club "<name>" { ... }` ノードが存在するか確認する。
