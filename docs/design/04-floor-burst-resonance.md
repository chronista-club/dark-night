# 04. club-unison × floor-burst 双方向 QUIC 共鳴ブリッジ設計

> **Status**: Active
> **Related**: spec 04 (`docs/spec/04-floor-burst-resonance.md`), `mem_1Chc2LeUbgKnpuJuTPTF3C`, `mem_1CheU7x8uXqDQ31RkyHHeg`
> **対象**: `crates/night-core/src/burst_resonance.rs`, `crates/dark-night/src/burst_bridge.rs`, `crates/dark-night/src/main.rs`

## Abstract

`floor-burst`（`club.chronista.floor_burst` プロトコル）との QUIC 通信を、`night-core::burst_resonance` の純粋な時間軸・シグナル計算層（`data` + `calculations`）と、`dark-night::burst_bridge` の非同期 `club-unison` I/O 層（`actions`）の 2 層に分離する。
メイン描画スレッド（Metal EDR 60–120fps）はロック競合のない共有スナップショットから毎フレーム現在のローカル単調時刻に対応する `ResonanceInput` を引き出すだけで完結し、ネットワーク遅延や再接続が描画フレームレートに一切影響しない構造とする。

## Architecture

```mermaid
flowchart LR
    subgraph FloorBurst["floor-burst Server (UDP/QUIC :7880)"]
        StateFeed["burst.state.feed<br/>(.timeline / .energy / .pulse / .cue)"]
        AudioFeed["burst.audio.feed<br/>(32B Header + 24/48 PCM)"]
        Control["burst.control<br/>(Join / FeedState)"]
    end

    subgraph DarkNight["DarkNight Process"]
        Bridge["burst_bridge Worker<br/>(tokio + club-unison)"]
        Buffer["night-core::burst_resonance<br/>TimedResonanceBuffer (Pure)"]
        Main["BunkerLiveApp (Main Thread)<br/>derive_bunker_uniforms -> Metal EDR"]
    end

    StateFeed -->|"Reliable Stream"| Bridge
    AudioFeed -->|"Reliable Raw Stream (Silent Sync)"| Bridge
    Bridge -->|"schedule_update / ingest_audio_chunk"| Buffer
    Buffer -->|"sample_at(local_now_us) -> ResonanceInput"| Main
    Main -->|"Camera / Knobs / P7 SendCue"| Bridge
    Bridge -->|"FeedState (camera / ceiling / floor / .cue)"| Control
```

## Data Model & Pure Calculations (`crates/night-core/src/burst_resonance.rs`)

1. **実時間 `TimeUs` クロックアンカー**:
   - `JoinReply` 受信時に `(server_anchor_us = timeline.time_origin_us, local_anchor_us = local_now_us)` を初期化する。
   - `burst.audio.feed` から 32-byte `AudioChunk`（`[0..8] seq`, `[8..16] begin_time_us`, `[16..24] begin_beats`, `[24..26] num_frames`, `[26..30] sample_rate`, `[30] channels`, `[31] codec`）が届くたび、`(server_anchor_us = begin_time_us, local_anchor_us = local_now_us)` を更新する（音声チャンクが流れていない Free-Time 時は最新の状態イベント時刻または `time_origin_us` から実時間経過 `local_now_us - local_anchor_us` を加算する）。
   - これによりスピーカー出力を持たない無音クライアントでありながら、毎フレーム `playhead_time_us = server_anchor_us + (local_now_us - local_anchor_us)` で滑らかに実時間進行する。
2. **PCM エネルギー自動補完**:
   - `.energy` スロットが直近 `250ms` 以内に届いている場合はその `rms` / `peak`（トラック情報付き正本）を使用し、`.energy` を送らない生 PCM ストリームのみの場合は `AudioChunk` ペイロード（`PcmS24Le = 1` / `PcmF32Le = 2`）から直接 `rms` / `peak` を算出し、無音停止後 `250ms` を過ぎたら指数減衰させる。
3. **送出差分プランナ `OutboundSurfaceTracker`**:
   - 前回送出したカメラ ID・照明状態・`emitted_cue_count` と現在の `ControlSurfaceState` を比較し、変化したスロットのみ `OutboundFeedItem { slot, value }` を返す。
   - 連続ノブ回転で QUIC RPC を飽和させないよう、`ceiling` / `floor` の連続更新は `33ms`（約 30Hz）間隔でコアレス送出し、`camera` 切替と `.cue` トリガーは遅延ゼロで即時送出する。

## やってはいけない

- **`DarkNight` で `burst.audio.feed` を CoreAudio スピーカーに出力しない**: 同じ Mac で稼働する `Ladyland` や `floor-burst view` と音が重なりフランジャー状の二重再生になる。`burst.audio.feed` は必ず無音で `TimeUs` アンカーとエネルギー計測のみに消費する。
- **`FeedAcceptor::register` を `Join` リクエスト送信後に呼ばない**: `floor-burst` サーバーは `Join` ハンドラ内で即座に `burst.state.feed` と `burst.audio.feed` のサーバ起点ストリームを開くため、`client.connect` / `Join` より前に `FeedAcceptor::register` を済ませないとストリームを取り逃す。
- **予約スロット `.timeline` や `.presence` へ `FeedState` を送らない**: `floor-burst` サーバー仕様上これらは予約スロットでありエラー応答となるため、`DarkNight` が送出するスロットは `"camera"`, `"ceiling"`, `"floor"`, `".cue"` に限定する。
- **ノブ操作の毎ティックごとに無制限で `FeedState` RPC を直列待機しない**: 最新状態のみを `watch` チャネルに畳み込み（coalesce）、33ms ペーシングで非同期送出することで手元のレスポンスとネットワーク負荷を両立させる。
- **パッド押下時刻（`Flash` / `ReleaseOverrides`）と `sample_resonance` の `TimeUs` 時間軸を混ぜない**: 接続中は `burst_bridge.playhead_at(now)` で同じ `floor-burst` 時間軸の `TimeUs` を刻印し、切断や `SetTimeline` 巻き戻しで `playhead < recorded_at` になった場合は負の経過時間を 0 クランプせず期限切れとして扱う。また途中参加・再接続時は `OutboundSurfaceTracker::with_cue_baseline` を用い、接続前に押された過去の `emitted_cue_count` を誤再送しない。

## Status log

- 2026-12-03: M2-b 初版作成（`club-unison` QUIC 双方向共鳴ブリッジ設計）。
- 2026-12-05: `club-unison` `v2.5.0`（既定 ECDSA P-384 証明書 ＋ 耐量子ハイブリッド鍵交換 `X25519MLKEM768`）へ依存更新（`mem_1ChhnvSfXMJhAQKmrjoP9Z`）。
- 2026-12-29: L4 防御監査反映（`mem_1CiUUHMrLzdykKhENDyDdy`, F-16 — `TimedResonanceBuffer` の受理スロット allowlist 化とインジェスト時軽量構造体変換による 60fps JSON クローン廃止、`.cue` `kind <= 64B` 制限、極値 `TimeUs` および `seq <= prev_seq` チャンクによる時計汚染防止）。
