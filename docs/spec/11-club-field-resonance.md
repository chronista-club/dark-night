# 11. `club-field` FieldSlave 双方向共鳴

> **Status**: Active（実機セッション確認待ち）
> **Related**: spec 04 (`docs/spec/04-floor-burst-resonance.md`), spec 10 (`docs/spec/10-standalone-demo-and-i18n.md`), design 11 (`docs/design/11-club-field-resonance.md`), `mem_1Ci8fp9GP8m7ArbhDKgPJd`, `mem_1Ci8fi2Qxccmv5pxCt61hn`, `[[floor-burst-ladyland-timeus-resonance-architecture]]` (`mem_1Chc2LeUbgKnpuJuTPTF3C`)
> **対象**: `crates/night-core/src/{field_resonance,demo,locale,burst_resonance}.rs`, `crates/dark-night/src/{field_bridge,main}.rs`

## Abstract

`DarkNight` を、手元に常駐する `club-field`（`fieldd`、既定 `[::1]:7879`）の Field（既定 `#studio`）へ **`FieldSlave`** として入場させる。`Ladyland` が同じ Field に置く `ladyland.tracks` / `.pulse` / `.energy` / `.cue` を受けてバンカーを共鳴させ、`DarkNight` 側の `camera` / `ceiling` / `floor` / `.cue` を同じ Field に置き返す。`floor-burst`（`127.0.0.1:7880`、24/48 PCM 音声アンカー）経路はそのまま共存し、繋がっていれば最優先される。

## Motivation

1. **音声サーバ無しでもバンドと同期したい**: `floor-burst` は PCM を流すため重い。`Ladyland` 単体のリハーサルや、`floor-burst` を立てない日常の演奏では、変動駆動の軽い slot だけで「5人目のバンドメンバー」として呼吸を合わせたい。
2. **4兄弟が同じ場所を見る**: `club-field` は Chronista Club の共有の場。`Ladyland` も `DarkNight` も同じ Field の写し（Slave）を持つことで、互いの状態（トラック・テンポ・カメラ・照明・Cue）を直接参照できる。
3. **既存経路を壊さない**: visionOS 向け `night-ffi` の純粋境界と `floor-burst` 経路はそのまま。

## Scope

### In Scope
- 正規アドレス `#<name>` / `@<owner>#<name>` のパースと、CLI / 環境変数 / 既定値による接続設定。
- Field slot → `ResonanceInput` 変換（`night-core::field_resonance`、IO 無し）。
- `floor-burst` ＞ `club-field` ＞ `Demo:124BPM` ＞ 無音待機の優先調停と HUD 表示。
- `FieldSlave` 非同期ブリッジ（`dark-night::field_bridge`）: 入場・snapshot 反映・差分送出・5 秒間隔の静かな再接続・450ms 以内の退室。

### Out of Scope
- visionOS（`night-ffi`）からの `club-field` 直接入場（純粋境界を守るため。必要になったら別 spec）。
- `club-field` のクラウド Field・中継（`relay`）・認証。`FieldSlave` は loopback 専用。
- `@local` などの予約語（作らない）。

## Requirements

### REQ-FLD-001: 正規アドレスと接続設定
**Acceptance Criteria:**
- [x] `#<name>` → `owner = ""`、`@<owner>#<name>` → `owner = "<owner>"` にパースし、`canonical()` / `Display` はその逆写像になる。
- [x] 空文字・空白混入・`#` 無し・複数 `#`・空 `name`・`name` 内の `@`・先頭 `@` 無しの非空 `owner`・`@#name`（空 owner）・owner 内の `@` を拒否する。
- [x] エンドポイントは `--field-addr` ＞ `DARK_NIGHT_FIELD_ADDR` ＞ `[::1]:7879`、ターゲットは `--field` ＞ `DARK_NIGHT_FIELD_TARGET` ＞ `#studio`。不正な環境変数値は警告して既定に戻す（CLI の不正値は起動エラー）。
- [x] `--no-field` または `DARK_NIGHT_FIELD=0`（`false` / `off` / `no` も可）で無効化し、バックグラウンドスレッドを 1 本も起こさない。

### REQ-FLD-002: Field slot → `ResonanceInput` 変換と優先調停
**Acceptance Criteria:**
- [x] slot ごとに `rev` が単調増加したときだけ受理する。未知の slot（`camera` / `ceiling` / `floor` 等）は共鳴に使わない。
- [x] 入場時 snapshot に残っていた過去の `.cue` はベースライン記録のみで発火しない。ライブ更新（`rev` > ベースライン）でのみ `cue_kind` / `cue_at_time_us = local_now` を立てる。`DarkNight` 自身の echo（`label = "dark-night"`）では発火しない。
- [x] `.energy` は `[0, 1]` クランプ・NaN/null 安全で、強制減衰せず最新値を保持する。`.energy` が無く `ladyland.tracks` だけあるときは `peak = max(level)`、`rms = sqrt(mean(level²))` で導出する。
- [x] `.pulse` の `bpm` は `1..=1000` 以外・NaN を `None` とする。`playhead_time_us` は常に `local_now`。再生中かつ有効な `(bpm, story_beat ≥ 0)` のとき `time_origin_us` を `story_beat` に位相ロックし、初回・再生開始・BPM 変化・25ms 超のずれ（シーク）でのみ再アンカーする。それ以外は `time_origin_us = 0`。
- [x] `floor-burst`（接続中・有効）＞ `club-field`（接続中・有効・音楽信号あり）＞ `Demo:124BPM`（有効時）＞ 無音待機 の順で調停する。既存 `resolve_effective_resonance` は後方互換のまま。
- [x] HUD は `FloorBurst:LIVE` を最優先、`club-field` 接続中は `Field:#studio`、空 Field で Demo 動作中は `Field:#studio+Demo:124BPM`（`ja`: `+デモ:124BPM`）。Field 未接続時の表示は従来と完全一致。
- [x] `DarkNight` が送出する `.cue` は `{"seq": emitted_cue_count, "kind": "drop", "label": "dark-night"}`（`Ladyland` の `ClubFieldCueEvent.seq: UInt64` 必須に対応、`floor-burst` の `WireCue` とも後方互換）。

### REQ-FLD-003: `FieldSlave` 非同期双方向同期と 5s 静音再接続
**Acceptance Criteria:**
- [x] 専用スレッド `dark-night-field`（`current_thread` Tokio runtime）で `FieldSlave::join` し、snapshot を反映してから `Connected` を通知する。
- [x] 入場直後は `OutboundSurfaceTracker::with_cue_baseline` で初期 `camera`（と手動 override 中の `ceiling` / `floor`）だけを送り、入場前に押された `SendCue` は送らない。
- [x] セッション中、受信 slot を反映して `SignalTick` を通知し、`ControlSurfaceState` の差分を compact JSON で `set_bytes` する（連続ノブ `ceiling` / `floor` は 33ms コアレス、離散 `camera` / `.cue` / `released` は即時）。
- [x] `fieldd` 未起動・切断時はエラーを連打せず（初回だけ 1 行ログ）5 秒間隔で再試行し、再起動した `fieldd` へ自動で入り直す。
- [x] ハンドルの `drop` は 450ms 以内に `FieldSlave::leave()` を済ませてスレッドを join し、Field 側の visitor が退室する。
- [ ] 実機セッション（`Ladyland` ⇄ `fieldd` ⇄ `DarkNight`）での目視確認（**実機確認待ち**）。

## Status log

- 2026-12-19: 初版作成。`club-field` Step 2 マージ済み rev `5fd9aa801aea3b68855763a4b84a86f5e586e266`（PR #7: `#<name>` / `@<owner>#<name>` & `[::1]:7879` 既定）に追従（`mem_1Ci8fp9GP8m7ArbhDKgPJd`）。
