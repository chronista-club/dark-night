# 03. lnx-client × AKAI LPD8 mk2 ブリッジ・RGB LED 投影設計

> **Status**: Active
> **Related**: spec 03 (`docs/spec/03-lnx-lpd8-bridge.md`), `mem_1CheETqBNExNC8FsQCiWfi`, `mem_1CheEjktMSxYknKkXdCde6`
> **対象**: `crates/night-core/src/lpd8_midi.rs`, `crates/dark-night/src/lnx_bridge.rs`, `crates/dark-night/src/main.rs`

## Abstract

spec 03 を実現するため、MIDI バイト列の解釈と RGB LED SysEx 構築をすべて `night-core::lpd8_midi` の純粋層（`data` + `calculations`）へ分離し、`dark-night::lnx_bridge` の薄い I/O 層（`actions`）で `lnx-client`（QUIC `gear` チャネル）および `Lnx/dark-night/<lease_token>/...` 仮想 CoreMIDI Source と結線する。

## Architecture

```mermaid
flowchart LR
    LnxSrv["lnx-server<br/>gear 'lpd8' lease 管理"] <-->|"QUIC gear channel<br/>Hello / SetEnabled / SendMidi / Quiesced"| Worker["lnx_bridge Worker<br/>(tokio background thread)"]
    VirtualIn["CoreMIDI Virtual Source<br/>Lnx/dark-night/&lt;lease&gt;/... | LPD8 mk2"] -->|"raw MIDI packets"| Decoder["night-core::lpd8_midi<br/>Lpd8MidiMapper (Pure)"]
    Decoder -->|"Lpd8InputEvent (Knob / Pad)"| Winit["winit EventLoopProxy<br/>BunkerLiveApp"]
    Winit -->|"ControlSurfaceState"| LedPure["encode_lpd8_led_sysex<br/>swap_pad_rows -> 56B SysEx"]
    LedPure -->|"SendMidi via lnx-client"| LnxSrv
```

## Data Model

### 1. 純粋デコーダ & LED エンコーダ (`crates/night-core/src/lpd8_midi.rs`)
`Ladyland`（`Lpd8Kit`）の実機ダンプ・実測知見と 100% 整合するテーブルを持つ：
- **ノブ CC テーブル（K1〜K8 = index `0..=7`）**:
  - Program 1: `[79, 80, 81, 82, 83, 84, 85, 86]`
  - Program 2: `[87, 88, 89, 90, 91, 92, 93, 94]`
  - Program 3: `[102, 103, 104, 105, 106, 107, 108, 109]`
  - Program 4: `[110, 111, 112, 113, 114, 115, 116, 117]`
  - 工場出荷初期帯（他テーブルと非衝突）: `[70, 71, 72, 73, 74, 75, 76, 77]`
- **パッド Note テーブル（上段 `0..=3` → 下段 `4..=7`）**:
  - Program 1: `[44, 45, 46, 47, 40, 41, 42, 43]`（および MPC 標準下段 `[36, 37, 38, 39]`）
  - Program 2: `[52, 53, 54, 55, 48, 49, 50, 51]`
  - Program 3: `[60, 61, 62, 63, 56, 57, 58, 59]`
  - Program 4: `[68, 69, 70, 71, 64, 65, 66, 67]`
- **パッド CC テーブル（CC モード時、立ち上がりエッジ `prev < 64 && val >= 64` で発火）**:
  - Program 1: `[12, 13, 14, 15, 16, 17, 18, 19]`
  - Program 2: `[20, 21, 22, 23, 24, 25, 26, 27]`
  - Program 3: `[33, 34, 35, 36, 37, 38, 39, 40]`
  - Program 4: `[41, 42, 43, 44, 45, 46, 47, 48]`
- **56-byte フル RGB LED フレーム**:
  - 論理席 `0..4`（上段: カメラ 1〜4）と `4..8`（下段: Blackout / Flash / Cue / Release）から `[Rgb8; 8]` を計算し、`swap_pad_rows` で `[pads[4], pads[5], pads[6], pads[7], pads[0], pads[1], pads[2], pads[3]]` に並べ替えてから `F0 47 7F 4C 06 00 30 <48 data bytes> F7` にパックする。

### 2. `lnx` ブリッジ境界ガード (`crates/dark-night/src/lnx_bridge.rs`)
- **ポート認可純粋関数 `is_authorized_lnx_port(port_name, client_id, lease_token)`**:
  - 接頭辞 `format!("Lnx/{client_id}/{lease_token}/")` に完全一致するポートのみ `true` を返す。
  - これにより物理ポート `"LPD8 mk2"` や他アプリ用 `"Lnx/vp/..."`、失効済み lease のポートを決して開かない。
- **ライフサイクル**:
  1. バックグラウンド `tokio` スレッドで `lnx_client::Client::connect_default` を試行（未起動時は 2 秒間隔で静かに再試行、`shutdown` シグナルで即時中断）。
  2. 初回 `Snapshot` で `gear_id == "lpd8"` が `present == true` かつ `assignment.client_id.is_none()`（誰も使っていない空き状態）なら `SetEnabled { gear_id: "lpd8", enabled: true, takeover: false }` を 1 度要求する（他アプリ使用中は奪わず、`lnx creare` での切り替えを待つ）。
  3. `Phase::Active` かつ自セッションの `lease` が有効になったら、`native_ports.inputs` から認可済み仮想 Source に CoreMIDI 接続し、`native_ports.outputs` へ初期 LED SysEx（`SendMidi`）と 55ms ペーシング付きの Program GET（`0x03`, Program 1〜4）を送る。
  4. `Event::Quiesce` または `Phase != Active` を検知したら、即座に CoreMIDI 接続を drop して `client.quiesced(...)` を送信する。

## やってはいけない

- **`Lnx/dark-night/<lease_token>/` 以外の CoreMIDI ポートを絶対に開かない**: 「親切心」で物理 `"LPD8 mk2"` へのフォールバックを入れると、`ladyland` や `vp` 操作中に裏で `DarkNight` が誤作動する。
- **LPD8 mk2 の LED SysEx を論理席順のまま送らない**: 実機の LED セル配列は下段（Pad 1-4 印字側）が先頭のため、`swap_pad_rows` を忘れると上段カメラと下段アクションの光が上下逆転する。
- **パッド CC モードで値 `0`（リリース時）や連続同値でもトリガーしない**: `Blackout` トグルを押して離した瞬間に元に戻ってしまう事故を防ぐため、CC パッドは必ず `>= 64` への立ち上がりエッジのみで 1 回発火させる。
- **LED SysEx を毎フレーム無条件に連投しない**: LPD8 mk2 の SysEx 処理時間（約 100ms 級）を詰まらせないよう、8 パッドの `[Rgb8; 8]` シャドウ状態が変化した時だけ `SendMidi` を送る。

## Status log

- 2026-12-03: M2-a 初版 Draft 作成（`lnx` 専用ブリッジと LPD8 mk2 双方向プロトコル設計）。
