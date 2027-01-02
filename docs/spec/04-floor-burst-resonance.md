# 04. floor-burst QUIC ネットワーク共鳴（TimeUs × .energy / .pulse / .cue 双方向接続）

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 03 (`docs/spec/03-lnx-lpd8-bridge.md`), `mem_1Chc2LeUbgKnpuJuTPTF3C`, `mem_1CheU7x8uXqDQ31RkyHHeg`
> **対象**: `crates/night-core/src/burst_resonance.rs`, `crates/dark-night/src/burst_bridge.rs`, `crates/dark-night/src/main.rs`

## Abstract

`DarkNight`（Field Synthesizer — Spatial Performance Instrument）を `floor-burst`（`club.chronista.floor_burst` QUIC プロトコル、既定 `127.0.0.1:7880`）へ双方向接続する。
`Ladyland` や `floor-burst feed` から流れる実時間 `TimeUs` の音声チャンクと共鳴シグナル（`.energy` / `.pulse` / `.cue`）をスピーカー無音のままマイクロ秒精度で購読して地下要塞の光・床反射・ヘイズ・カメラ呼吸を共鳴させるとともに、`DarkNight` で演奏したカメラカット・空間照明・アイコンタクト `.cue`（`P7` パッド / `C` キー）を `FeedState` で `floor-burst` の場へ送出する。

## Motivation

1. **実時間 `TimeUs` 土台でのバンド共鳴（BPM 強制なし）**:
   - `mem_1Chc2LeUbgKnpuJuTPTF3C` の裁定どおり、絶対 BPM マスターの強制を持たず、単調増加する物理時間 `TimeUs` 上で音の熱量（`.energy`）・任意の脈動（`.pulse`）・展開の目配せ（`.cue`）を受け取り、LPD8 の `K7`（共鳴感度）と `P8`（手動 Override の滑らか解除）で生音と呼吸を合わせる。
2. **二重モニター防止のための無音 `TimeUs` 同期**:
   - 同一 Mac 上で `Ladyland` や `floor-burst view` が既に CoreAudio 出力を行っている環境で `DarkNight` までスピーカー再生するとコムフィルタ（二重再生）が発生するため、`burst.audio.feed` は `TimeUs` アンカー同期と PCM エネルギー補完のみに使用し、スピーカー出力は行わない。
3. **単独起動耐性と自動合流**:
   - `floor-burst` サーバーが未起動でも `DarkNight` 単体で即座に演奏でき、後から `floor-burst server` が起動すれば 2 秒周期の再試行で自動的に Join して `[Burst:live]` に遷移する。

## Scope

### In Scope
- `night-core::burst_resonance`:
  - `floor-burst` 互換の `BurstTimeline`・`BurstSlotValue`・`BurstSlotUpdate` 時刻順バッファ（`at_time_us <= playhead_time_us` 確定昇格）
  - `.energy` / `.pulse` / `.cue` の `NaN` / `null` / 範囲外数値に耐える安全な抽出と、32-byte `AudioChunk` ヘッダ（`PcmS24Le` / `PcmF32Le`）からの `TimeUs` アンカー更新および `.energy` 未着時の PCM RMS / Peak フォールバック算出
  - `ControlSurfaceState` 変化から `floor-burst` へ返す `camera` / `ceiling` / `floor` / `.cue` 用 `FeedState` ペイロード構築
- `dark-night::burst_bridge`:
  - `club-unison`（`club.chronista.floor_burst`）QUIC クライアントによる `Join`、`burst.state.feed` / `burst.audio.feed` 購読、および `burst.control` `FeedState` デバウンス送出
  - 未起動時 2 秒再試行・`300ms` 境界付き高速シャットダウン
- `dark-night` CLI / Live Window:
  - `--burst <ADDR>`（既定 `127.0.0.1:7880`）および `--no-burst` オプション
  - ウィンドウタイトル `[Burst:wait]` ⇔ `[Burst:live]` 表示、`P7` パッドおよび `C` キーによる `.cue` アイコンタクト送出

### Out of Scope
- `DarkNight` プロセスからの CoreAudio スピーカー出力（二重モニター防止のため意図的に非対象）
- 別マシン間の `GhostXForm` クロックドリフト自動推定
- Vision Pro `CompositorServices` / Meta Quest `OpenXR` 空間ダイブ（M3）

## Requirements

### REQ-M2B-001: 時刻付き共鳴バッファと `TimeUs` アンカー補間
**Acceptance Criteria:**
- [x] `TimedResonanceBuffer` は初期 `slots` / `history` と後続 `StateUpdate` を `rev` および `at_time_us <= playhead_time_us` 規則で昇格させ、未来時刻の予約 `.cue` や状態更新をフライング適用しない。
- [x] `.energy` / `.pulse` / `.cue` に `null` や負値・過大値が含まれていてもパニックや `NaN` 汚染を起こさず `ResonanceInput` へ正規化でき、`.energy` 未着時は 32-byte `AudioChunk`（`PcmS24Le` / `PcmF32Le`）から RMS / Peak と `TimeUs` アンカーを補完できる。

### REQ-M2B-002: 空間操作・アイコンタクト `.cue` の送出ペイロード導出
**Acceptance Criteria:**
- [x] カメラ切替時に `slot = "camera"`（`{"rig": "<camera_id>"}`）、空間ノブ / Blackout / Flash 操作時に `slot = "ceiling"` / `"floor"`（`intensity` 等を含む JSON）、`P7 (SendCue)` または `C` キー押下時に `slot = ".cue"`（`{"kind": "drop", "label": "dark-night"}`）の送出差分を生成できる。

### REQ-M2B-003: `club-unison` QUIC 双方向ブリッジと高速シャットダウン
**Acceptance Criteria:**
- [x] ローカル QUIC `floor-burst` サーバーに対して `Join` し、サーバーからの `.energy` / `.pulse` / `.cue`・`AudioChunkRaw` ストリーム受信と、`DarkNight` からの `FeedState`（`camera` / `ceiling` / `.cue`）送出が往復で成立する。
- [x] サーバー未起動時も UI スレッドをブロックせず待機し、`Drop` 時は `450ms` 未満でクリーンに停止する。

### REQ-M2B-004: ライブセッションでの `floor-burst` × `DarkNight` × `LPD8` 共鳴確認
**Acceptance Criteria:**
- [ ] `floor-burst` 稼働中に `cargo run --release -p dark-night` を起動すると `[Burst:live]` となり、流れる音のエネルギー・Cue に地下要塞の天井 5 色グリッドと床面反射が共鳴し、`K7`（共鳴感度）・`P8`（Override 解除）・`P7` / `C`（Cue 送出）が機能する（実機確認待ち）。

## Status log

- 2026-12-03: M2-b 初版作成（`mem_1CheU7x8uXqDQ31RkyHHeg` に基づく `floor-burst` QUIC 双方向共鳴仕様）。
