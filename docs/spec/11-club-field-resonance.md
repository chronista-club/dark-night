# 11. `club-field` FieldSlave 双方向共鳴（統一 SSOT スキーマ: `sound.*` & `vision.*`）

> **Status**: Active（実機セッション確認待ち）
> **Related**: spec 04 (`docs/spec/04-floor-burst-resonance.md`), spec 10 (`docs/spec/10-standalone-demo-and-i18n.md`), design 11 (`docs/design/11-club-field-resonance.md`), `mem_1CiSKWvEa1ea4Sx1Cjvf34`, `mem_1CiPnXxb7TUmHMoHjiG175`, `mem_1CiGQPaCAiXNcKth2AEVGE`, `mem_1CiGQ2N7oEWaxU7eZrnL54`, `mem_1CiCXmYmkiPEX9Fz33J2Vw`, `mem_1CiBoJfWAz2HpqqSsT4zsL`, `mem_1CiCXQBCda1Bm4EcTt3V2a`, `mem_1Ci8fi2Qxccmv5pxCt61hn`
> **対象**: `crates/night-core/src/{field_resonance,eval,demo,locale}.rs`, `crates/dark-night/src/{field_bridge,main}.rs`

## Abstract

`DarkNight` を、手元に常駐する `club-field`（`fieldd`、既定 `[::1]:7879`）がホストする Field（`presence.List` により手元の `~hq` 等を自動検出、`List` 未対応時のみ `~hq` フォールバック）へ **`FieldSlave`** として入場させる。`club-field` (`unison::sync`) を唯一の SSOT とする統一スキーマに基づき、`Ladyland` が置く 4 パートステム **`sound.{guitar,bass,drums,kbd}`**・**`.pulse`**・**`.cue`** を購読してバンカーを共鳴させると同時に、空間状態 **`vision.{camera,light}`** と **`.cue`** を `DarkNight` ⇄ `Lnx Create`（Mac / iPad / iPhone）間で双方向 `Set` / 追従する。旧 `ladyland.tracks` / `.energy` / 旧トップレベル `camera`・`ceiling`・`floor` の互換層は `club-field` 上に一切残さない（`floor-burst` `:7880` 音声アンカー経路は独立プロトコルとしてそのまま共存する）。

## Motivation

1. **`club-field` を唯一の SSOT とする 4 ステム＋2 ビジョン構造**:
   - `Ladyland` の Compose 演者コンテナ（`Guitar` / `Bass` / `Drums` / `Kbd`）からの Sound 4 本と、`DarkNight` / `Lnx Create` の Vision 2 本（`vision.camera` / `vision.light`）が `club-field` に集まる直交メンタルモデルへ直行統一する（`mem_1CiCXQBCda1Bm4EcTt3V2a`）。
2. **`Lnx Create` からの双方向空間操作**:
   - `DarkNight` が自身のカメラ・照明を `vision.camera` / `vision.light` へ投影するだけでなく、iPad / iPhone / Mac の `Lnx Create` コックピットから `vision.camera` や `vision.light`（Blackout / Release / Intensity）が `Set` された際にも `DarkNight` の Slave が即座に追従し、バンカー空間と LPD8 LED へ反映する。
3. **既存経路を壊さない**:
   - visionOS 向け `night-ffi` の純粋境界（`night-core` への OS / ネットワーク依存追加ゼロ）と `floor-burst`（`127.0.0.1:7880`、24/48 PCM 音声アンカー）経路は無変更で維持する。

## Scope

### In Scope
- 正規アドレス `~<name>` / `@<owner>~<name>`（全角チルダ `〜` / `～` 正規化、`#` は Room 記号として案内拒否）のパースと、CLI / 環境変数 / `presence.List` 自動検出・optional `join_token` による接続設定。
- `sound.{guitar,bass,drums,kbd}` 4 パートステム + `.pulse` + `.cue` → `ResonanceInput` 変換（`night-core::field_resonance`、IO 無し）。
- `vision.camera`（`wide` / `stage` / `crowd` / `orbit`）および `vision.light`（`ceiling` / `floor` / `blackout` / `released` / `density` / `accent_mix`）の双方向送出・外部 `Set` 追従（自己 `Set` の確定 `rev` 記録によるエコーループ防止）。
- グローバル単調増加 `seq` を保証する `.cue`（`drop` / `build` / `break` / `pulse`）双方向共鳴。
- `floor-burst` ＞ `club-field` ＞ `Demo:124BPM` ＞ 無音待機の優先調停と HUD 表示。

### Out of Scope
- `club-field` における旧 `ladyland.tracks` / `.energy` / 旧トップレベル `camera`・`ceiling`・`floor` の後方互換層（`deprecate` 期間ゼロで廃止）。
- visionOS（`night-ffi`）からの `club-field` 直接入場。
- `@local` などの予約語（作らない）。

## Requirements

### REQ-FLD-001: 正規アドレス (`~<name>` / `@<owner>~<name>`) と `presence.List` 自動検出・認可トークン接続設定
**Acceptance Criteria:**
- [x] `~<name>` → `owner = ""`、`@<owner>~<name>` → `owner = "<owner>"` にパースし（全角チルダ `〜` U+301C / `～` U+FF5E も半角 `~` として読み）、`canonical()` / `Display` は常に半角 `~` の逆写像になる。
- [x] `#` 混入（Room の記号として案内拒否）、空文字・空白混入・`~` 無し・複数 `~`（全角含む）・空 `name`・`name` 内の `@`・先頭 `@` 無しの非空 `owner`・`@~name`（空 owner）・owner 内の `@` を拒否する。
- [x] エンドポイントは `--field-addr` ＞ `DARK_NIGHT_FIELD_ADDR` ＞ `[::1]:7879`。ターゲットは `--field` ＞ `DARK_NIGHT_FIELD_TARGET` が明示されていればそれを使用し、**どちらも未指定のときは接続時に `presence` チャネル上で `List`（`{}` → `{"fields": [{"owner": "", "name": "hq"}]}`）を呼んで手元 Field（`owner == ""` 最優先、無ければ `fields[0]`）を自動選択して `Join` する**（`List` 未対応・空リスト時のみ `~hq` にフォールバック）。不正な環境変数値は警告して既定動作（自動検出）に戻し、HUD（`Field:~hq` 等）も実際に `Join` した Field 名を動的表示する。
- [x] 入場券 `join_token`（Chronista Hub 署名 EdDSA JWT）は `--field-token` ＞ `DARK_NIGHT_FIELD_TOKEN` ＞ `CLUB_FIELD_JOIN_TOKEN`（空・空白のみは無視）で解決し、設定時のみ `JoinRequest.join_token` に載せ、Debug 出力ではマスクする。
- [x] `--no-field` または `DARK_NIGHT_FIELD=0`（`false` / `off` / `no` も可）で無効化し、バックグラウンドスレッドを 1 本も起こさない。

### REQ-FLD-002: 4 パートステム (`sound.*`)・Pulse・Cue 共鳴と優先調停
**Acceptance Criteria:**
- [x] slot ごとに `rev` が単調増加したときだけ受理する。旧 `ladyland.tracks` / `.energy` / トップレベル `camera`・`ceiling`・`floor` は `club-field` 共鳴では一切解釈しない。
- [x] `sound.guitar` / `sound.bass` / `sound.drums` / `sound.kbd`（`{"level": 0..1, "peak": 0..1, "muted": bool, "voices": int, "active": string}`）を個別に保持し、`muted == true` のステムは実効出力 `0.0` とした上で、ソロ演奏でも十分な存在感を保ちつつ 4 パート合奏で最大 `1.0` へ膨らむ全体 `energy_rms` / `energy_peak` を合成する。
- [x] 入場時 snapshot に残っていた過去の `.cue` はベースライン記録のみで発火しない。ライブ更新（`rev` > ベースライン）でのみ `cue_kind`（`drop` / `build` / `break` / `pulse` 等）と `cue_at_time_us = local_now` を立てる。`DarkNight` 自身の echo（`label = "dark-night"`）では再発火しない。
- [x] `.pulse` の `bpm` は `1..=1000` 以外・NaN を `None` とする。`playhead_time_us` は常に `local_now`。再生中かつ有効な `(bpm, story_beat ≥ 0)` のとき `time_origin_us` を `story_beat` に位相ロックし、初回・再生開始・BPM 変化・25ms 超のずれ（シーク）でのみ再アンカーする。
- [x] `floor-burst`（接続中・有効）＞ `club-field`（接続中・有効・音楽信号あり）＞ `Demo:124BPM`（有効時）＞ 無音待機 の順で調停する。
- [x] `DarkNight` が送出する `.cue` は、Field 上で観測済みの最大 `seq` とローカル送信フロアの最大値 `+ 1` を採番した `{"seq": <u64>, "kind": "drop", "label": "dark-night"}` とする。

### REQ-FLD-003: `vision.{camera,light}` 双方向 Slave 同期と 5s 静音再接続
**Acceptance Criteria:**
- [x] `DarkNight` の空間状態は `vision.camera`（`{"rig": "wide" | "stage" | "crowd" | "orbit"}`）および `vision.light`（`{"ceiling": f64, "floor": 0..1, "blackout": bool, "released": bool, "density": 0..1, "accent_mix": 0..1}`）の 2 slot のみへ compact JSON で送出する（連続ノブ変化は 33ms コアレス、離散イベントは即時）。
- [x] 外部（`Lnx Create` や `field set`）が `vision.camera` または `vision.light` を `Set` したとき（自身の `set_bytes` が確定した `rev` 以外の更新）、`DarkNight` はカメラリグ切替・Blackout トグル・照明ノブ値・`ReleaseOverrides`（`released: true` 時 `0.35s` 減衰復帰）を自身の `ControlSurfaceState` に反映して追従し、無限エコーループを起こさない。
- [x] `fieldd` 未起動・切断時はエラーを連打せず 5 秒間隔で再試行し、ハンドルの `drop` は 450ms 以内に `FieldSlave::leave()` を完了して退室する。
- [ ] 実機セッション（`Ladyland` ⇄ `fieldd` ⇄ `Lnx Create` ⇄ `DarkNight`）での目視確認（**実機確認待ち**）。

## Status log

- 2026-12-19: 初版作成。`club-field` Step 2 マージ済み rev `5fd9aa801aea3b68855763a4b84a86f5e586e266` に追従（`mem_1Ci8fp9GP8m7ArbhDKgPJd`）。
- 2026-12-20: 統一 SSOT 直行スキーマ（`sound.{guitar,bass,drums,kbd}` 4 ステム & `vision.{camera,light}` 双方向同期、旧互換層ゼロ）へ刷新（`mem_1CiCXmYmkiPEX9Fz33J2Vw` / `mem_1CiBoJfWAz2HpqqSsT4zsL`）。
- 2026-12-22: ローカル Field 名の正本を `club-field` に一本化し、ターゲット未指定時の `presence.List` 自動検出（`#hq` 自動追従、`#studio` フォールバック）および HUD 動的更新を追加（`mem_1CiGQPaCAiXNcKth2AEVGE` / `mem_1CiGQ2N7oEWaxU7eZrnL54`）。
- 2026-12-27: Field 正規アドレス記号を `#`（Chronista Hub の Room 記号）から `~`（`~<name>` / `@<owner>~<name>`、全角チルダ正規化、`#` は Room 案内拒否、既定フォールバック `~hq`）へ改め、`club-field` rev `4c34aeaf096136d74f15cb0de7be3fa27df41242` および optional `join_token` に追従（`mem_1CiSKWvEa1ea4Sx1Cjvf34` / `mem_1CiPnXxb7TUmHMoHjiG175`）。
