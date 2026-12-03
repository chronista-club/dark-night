# 03. lnx 一本道による AKAI LPD8 mk2 実機接続と 8パッド フルRGB LED 投影

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 02 (`docs/spec/02-bunker-metal-renderer.md`), `mem_1CheETqBNExNC8FsQCiWfi`, `mem_1CheEjktMSxYknKkXdCde6`
> **対象**: `crates/night-core/src/lpd8_midi.rs`, `crates/dark-night/src/lnx_bridge.rs`, `crates/dark-night/src/main.rs`

## Abstract

`DarkNight` に物理コントローラ `AKAI LPD8 mk2`（`gear_id = "lpd8"`）を接続し、8 ノブ・8 パッドによる地下要塞のリアルタイム空間演奏と、8 パッドのフル RGB LED バックライト投影を実現する。
機材ルーティング基盤である **lnx（リンクス）** を唯一の MIDI 入出力経路とし、物理 CoreMIDI ポートの直接オープン（直読みフォールバック）は一切持たない。

## Motivation

1. **二重反応バグの構造的排除（lnx 一本道）**:
   - 各アプリ（`ladyland` / `vantage-point` / `dark-night`）が個別に物理 CoreMIDI ポート直読みフォールバックを持つと、`lnx` で所有権（lease）を切り替えたにもかかわらず裏のアプリまで同時に反応したり LED SysEx が競合したりする原因となる。
   - したがって物理機材との通信は `lnx-server` が lease 中に開く専用ブリッジ（`Lnx/dark-night/<lease_token>/...`）の一本に限定し、機材不在時は既存の Mac キーボード操作のみで完結させる。
2. **実機 LPD8 mk2 の Program 1〜4・Note / CC 両モードへの無設定対応**:
   - LPD8 mk2 は本体のボタンでパッド送信形式（Note / CC）や PROGRAM 1〜4 を切り替えられるため、どのモード・プログラムからでも同じ物理席（K1〜K8、上段 P1〜P4、下段 P5〜P8）がそのまま同じ空間操作に結びつくようにする。
3. **手元の 8 パッド RGB LED による空間状態フィードバック**:
   - LPD8 mk2 固有のフル RGB LED 一括 SysEx を用い、現在抜いているカメラカット、Blackout 状態、アクセント色、および手動 Override の有無を手元のパッド色に投影する。

## Scope

### In Scope
- `night-core::lpd8_midi`:
  - LPD8 mk2 のノブ CC（Program 1〜4 実機テーブル `79..=86` / `87..=94` / `102..=109` / `110..=117`、および工場出荷帯 `70..=77`）とパッド Note（Program 1〜4: 上段 `44..=47` / 下段 `40..=43` 等）・パッド CC（Program 1〜4: `12..=19` 等の立ち上がりエッジ検出）、さらに Program GET SysEx 応答（173B）からの動的テーブル更新
  - `ControlSurfaceState` から論理 8 パッド色を算出し、実機 LED セル順（下段先頭 `swap_pad_rows`）へ変換した 56-byte フル RGB LED SysEx 生成
- `dark-night::lnx_bridge`:
  - `lnx-client` を用いた `lnx-server` への `Hello (client_id: "dark-night", native_midi: true)` 接続と再接続ループ
  - `lpd8` が未割当（`assignment.client_id == None`）かつ接続中の場合の非競合 `SetEnabled (takeover: false)` 要求
  - 自セッションの lease に対応する `Lnx/dark-night/<lease_token>/...` 仮想 Source のみを開く CoreMIDI ブリッジ購読（物理ポート拒否ガード付き）
  - `Event::Quiesce` / `Phase::Releasing` 受信時の即時ブリッジ切断・LED 消灯・`Quiesced` 応答

### Out of Scope
- 物理 CoreMIDI ポート（`"LPD8 mk2"` 等、`Lnx/dark-night/` 接頭辞を持たないポート）の直接オープン（意図的に禁止）
- `floor-burst` QUIC ネットワーク同期（M2-b）

## Requirements

### REQ-M2A-001: LPD8 mk2 の 4 プログラム・Note/CC 両対応デコード
**Acceptance Criteria:**
- [x] Program 1〜4 のノブ CC（`79..=86`, `87..=94`, `102..=109`, `110..=117`、および標準 `70..=77`）を `Lpd8Knob`（`0..=7`）と正規化値 `0.0..=1.0`（`raw / 127.0`）へ変換できる。
- [x] パッドの `NoteOn`（velocity > 0、上段 `44..=47` → `Camera1..=4`、下段 `40..=43` → `Blackout / Flash / SendCue / ReleaseOverrides`、Program 2〜4 も同様）およびパッド CC モード（`12..=19` 等、押下 `>= 64` の立ち上がりエッジのみ発火し、離した `0` で二重発火しない）の双方を `Lpd8Pad` へ正確に変換できる。
- [x] 実機 Program GET 応答（`F0 47 7F 4C 03 ... F7`）を受信した際、そのプログラムのカスタム Note / CC 割り当てへ動的に追従できる。

### REQ-M2A-002: 実機セル順（`swap_pad_rows`）準拠の 56-byte フル RGB LED SysEx 生成
**Acceptance Criteria:**
- [x] `ControlSurfaceState` の状態（選択中カメラ P1〜P4、Blackout トグル P5、Flash P6、Cue P7、Override 有無 P8）から 8 パッドの RGB 色を導出できる。
- [x] 生成される LED SysEx は `F0 47 7F 4C 06 00 30` で始まる 56 bytes であり、論理上段（`0..4`）と論理下段（`4..8`）を入れ替えた実機セル順（下段が先）で 7-bit × 2 分割格納される。

### REQ-M2A-003: `lnx` 専用ブリッジ厳守と `Quiesce` ハンドシェイク
**Acceptance Criteria:**
- [x] 接続許可判定関数は `Lnx/dark-night/<active_lease_token>/` で始まるポート名のみを許可し、裸の `"LPD8 mk2"` や他アプリ用 `"Lnx/vp/..."` / `"Lnx/ladyland/..."`・古い lease token のポートをすべて拒否する。
- [x] `Quiesce` または lease 解放遷移を受けた際、ブリッジ入力を閉じて `Quiesced` を返し、他アプリへの引き渡しを妨げない。

### REQ-M2A-004: ライブウィンドウでの実機 LPD8 mk2 演奏と LED 同期
**Acceptance Criteria:**
- [x] `cargo run --release -p dark-night` 起動中、`lnx` 経由で LPD8 mk2 の 8 ノブ・8 パッドを操作するとリアルタイムに地下要塞の光・色・床反射・カメラが変化し、実機パッドの RGB LED も状態に追従する（実機確認完了 `mem_1CheEjktMSxYknKkXdCde6`）。

## Status log

- 2026-12-03: M2-a 初版作成・実機 `AKAI LPD8 mk2` × `lnx` 動作確認完了（`mem_1CheETqBNExNC8FsQCiWfi`, `mem_1CheEjktMSxYknKkXdCde6`）。
