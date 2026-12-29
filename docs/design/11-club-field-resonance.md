# 11. `club-field` FieldSlave 双方向共鳴 設計（統一 SSOT スキーマ）

> **Status**: Active
> **Related**: spec 11 (`docs/spec/11-club-field-resonance.md`), design 04 (`docs/design/04-floor-burst-resonance.md`), design 10 (`docs/design/10-standalone-demo-and-i18n.md`), `mem_1CiSKWvEa1ea4Sx1Cjvf34`, `mem_1CiPnXxb7TUmHMoHjiG175`, `mem_1CiGQPaCAiXNcKth2AEVGE`, `mem_1CiGQ2N7oEWaxU7eZrnL54`, `mem_1CiCXmYmkiPEX9Fz33J2Vw`, `mem_1CiBoJfWAz2HpqqSsT4zsL`, `mem_1CiCXQBCda1Bm4EcTt3V2a`
> **対象**: `crates/night-core/src/{field_resonance,eval,demo,locale}.rs`, `crates/dark-night/src/{field_bridge,main}.rs`

## Abstract

`club-field` (`unison::sync`) を唯一の SSOT とする統一スキーマ（`sound.{guitar,bass,drums,kbd}` / `.pulse` / `.cue` / `vision.{camera,light}`）を、「純粋計算層（`night-core::field_resonance`）＋ 専用スレッドの `FieldSlave` ブリッジ（`dark-night::field_bridge`）」の二層で実装する。`night-core` は引き続き OS / ネットワーク依存を一切持たず、`floor-burst`（`:7880`）の独立プロトコル層（`burst_resonance.rs` / `burst_bridge.rs`）も無変更で維持する。

## Architecture

```mermaid
flowchart LR
    subgraph LL["Ladyland (Compose 4 Stems)"]
        LLSlave["FieldLink (ConnectedSlave)"]
    end

    subgraph LNX["Lnx Create (Mac / iPad / iPhone)"]
        Cockpit["FieldCockpitView<br/>(lnx-server FieldHub Slave)"]
    end

    subgraph FD["club-field ([::1]:7879)"]
        Studio["Field ~hq (presence.List SSOT Origin)<br/>sound.{guitar,bass,drums,kbd}<br/>.pulse / .cue<br/>vision.{camera,light}"]
    end

    subgraph DN["DarkNight (macOS)"]
        subgraph Thread["thread dark-night-field"]
            Slave["FieldSlave<br/>own_vision_revs 記録"]
            Planner["FieldVisionPlanner<br/>(vision.camera / vision.light / .cue)"]
        end
        Buf["Arc&lt;Mutex&lt;Option&lt;FieldResonanceBuffer&gt;&gt;&gt;"]
        App["BunkerLiveApp<br/>ControlSurfaceState ⇄ VisionDirective"]
    end

    LLSlave -- "Set sound.* / .pulse / .cue" --> Studio
    Cockpit <-- "Watch & Set vision.* / .cue / mute" --> Studio
    Studio -- "feed: Update" --> Slave
    Slave -- "sound.* / .pulse / .cue" --> Buf
    Slave -- "外部 vision.* → VisionDirective" --> App
    Buf -- "sample_at(local_now)" --> App
    App -- "publish_surface" --> Planner
    Planner -- "Set vision.{camera,light} / .cue" --> Slave
    Slave -- "Set (確定 rev を own_vision_revs へ記録)" --> Studio
```

## Unified SSOT Slot Contract

| Slot | 主な書き手 | 読み手 | Compact JSON 形式 |
|---|---|---|---|
| `sound.guitar` | `Ladyland` / `Lnx` (mute) | `DarkNight`, `Lnx` | `{"level": 0.0..1.0, "peak": 0.0..1.0, "muted": false, "voices": 4, "active": "Dublin"}` |
| `sound.bass` | `Ladyland` / `Lnx` (mute) | `DarkNight`, `Lnx` | 同上 |
| `sound.drums` | `Ladyland` / `Lnx` (mute) | `DarkNight`, `Lnx` | 同上 |
| `sound.kbd` | `Ladyland` / `Lnx` (mute) | `DarkNight`, `Lnx` | 同上 |
| `.pulse` | `Ladyland` | `DarkNight`, `Lnx` | `{"bpm": 124.0, "playing": true, "story_beat": 16.0}` |
| `vision.camera` | `DarkNight`, `Lnx` | `DarkNight`, `Lnx`, `Ladyland` | `{"rig": "wide" \| "stage" \| "crowd" \| "orbit"}` |
| `vision.light` | `DarkNight`, `Lnx` | `DarkNight`, `Lnx`, `Ladyland` | `{"ceiling": 0.0..4.75, "floor": 0.0..1.0, "blackout": false, "released": false, "density": 0.0..1.0, "accent_mix": 0.0..1.0}` |
| `.cue` | 全員 | 全員 | `{"seq": <単調増加 u64>, "kind": "drop" \| "build" \| "break" \| "pulse", "label": "dark-night" \| "ladyland" \| "lnx"}` |

## Design Decisions

### 1. 4 パートステム (`sound.{guitar,bass,drums,kbd}`) のエネルギー合成
- 各ステムは `SoundStemKind::{Guitar, Bass, Drums, Kbd}` ごとに最新の `SoundStemState { level, peak, muted, voices, active }` を保持する。
- `muted == true` のステムは実効 `level = 0.0`, `peak = 0.0` とする。
- 全体 `energy_peak` は全 4 ステムの実効 `peak`（`peak.max(level)`）の最大値とする。
- 全体 `energy_rms` は、ソロパート 1 本だけの演奏でも空間が痩せず、かつ 4 パート全員が鳴ったときにフルバンドの厚みへ膨らむよう、発音中ステム（`effective_level > 1e-4`）の二乗平均平方根 `active_rms` と 4 パート全体の二乗平均平方根 `band_rms` を `0.65 * active_rms + 0.35 * band_rms` で合成して `[0.0, 1.0]` にクランプする（無音時は厳密に `0.0`、4 パート `1.0` 時は厳密に `1.0`）。

### 2. カメラリグ語彙と `clubs/bunker.kdl` の 1:1 対応
`clubs/bunker.kdl` の 4 台のカメラと `vision.camera` の標準 4 リグを双方向に全単射で対応付ける：
- `0` (`wide`) ⇔ `"wide"`（バンカー全景ワイド）
- `1` (`low-grid`) ⇔ `"crowd"`（フロア視点から天井グリッドを仰ぐ Crowd 視点）
- `2` (`silhouette`) ⇔ `"stage"`（中央モノリス・ステージ正面シルエット）
- `3` (`closeup`, `orbit-speed=0.04`) ⇔ `"orbit"`（ステージ近接オービット）

カスタム `.kdl` が `"stage"` / `"crowd"` / `"orbit"` の ID を直接持つ場合は名前一致を優先する。

### 3. `vision.light` の双方向写像と Blackout ノブ保護
- **送出（`DarkNight` → `vision.light`）**:
  - `dimmer = if surface.blackout { 0.0 } else { MasterDimmer }`
  - `ceiling = (k1 * 4.5 + 0.25) * dimmer`（既定 `k1 = 0.75` で `3.625`、`Lnx Create` の標準復帰値 `2.2` は `k1 ≈ 0.433`）
  - `floor = k4 * dimmer`（`0.0..=1.0`）
  - `density = k2`、`accent_mix = k3`
  - `blackout = surface.blackout`
  - `released = !light_overridden`（`blackout == false` かつ `K1..K4` に手動 override も Story 値も無い自動共鳴状態のとき `true`）
  - 初回 `Join` 直後にも現在の `vision.camera` と `vision.light` を送出するため、`Lnx Create` 側の Node Flow 上の Vision 2 ノードは接続直後から生きた値を表示できる（ただし入場時点の Field snapshot に既存の `vision.camera` / `vision.light` が置かれており、かつローカルが未 override の場合は Field 側の状態を先に引き継ぐ）。
- **受信（外部 `Lnx Create` / `field set` → `DarkNight`）**:
  - `released == true`: `surface.blackout = false` とし、`surface.hit_pad(Lpd8Pad::ReleaseOverrides, playhead)` を呼んで `0.35s` の指数減衰で自動共鳴へ滑らかに戻す。
  - `released == false`:
    - `surface.blackout = blackout` を反映する。
    - **`!blackout` のときのみ**、`ceiling` があれば `k1 = ((ceiling - 0.25) / 4.5).clamp(0.0, 1.0)`、`floor` があれば `k4 = floor.clamp(0.0, 1.0)`、`density` / `accent_mix` が指定されていれば `k2` / `k3` を `turn_knob` する（`Lnx Create` が Blackout ON 時に `ceiling: 0.0, floor: 0.0, blackout: true` を送っても、暗転解除後の元のノブ位置が `0.0` に潰れないよう保護する）。

### 4. 確定 `rev` 記録によるエコーループ完全防止
- `unison::sync::Slave::set_bytes` は Origin が確定採番した `SlotUpdate { slot, rev, .. }` を返す。
- `FieldSession` は自身が `set_bytes` で確定させた `vision.camera` / `vision.light` の `rev` を `own_vision_revs` に記録し、`slave.changed()` で同じ `(slot, rev)` が返ってきた際は自己エコーとして破棄する。
- さらに外部 `FieldVisionDirective` を受理した際は `FieldVisionPlanner::absorb_applied_directive` で該当 slot（`vision.camera` または `vision.light`）の送出プランナ状態のみを個別に同期させるため、外部 `Set` を受けた直後に無駄な送り返し `Set` が発生せず、かつ片側のみローカル override を持つ入場時にも override 側の初回 `Set` が失われない。

### 5. `.cue` のグローバル単調増加 `seq`
- `FieldVisionPlanner` は `FieldResonanceBuffer::last_cue_seq()`（snapshot および他メンバーのライブ `.cue` から観測した最大 `seq`）と自身の送信カウンタ `cue_seq_floor` を比較し、常に `max(observed, cue_seq_floor) + 1` で採番して `{"seq": next_seq, "kind": "drop", "label": "dark-night"}` を送出する。

### 6. `~` 正規アドレス・`presence.List` によるローカル Field（`~hq`）自動追従と `join_token`
- Chronista Hub の Room が `@<handle>#<slug>` になったことに伴い、Field アドレスは `~<name>` / `@<owner>~<name>`（全角 `〜` / `～` は半角 `~` に正規化、`#` 混入は Room 記号として案内エラー）とする。
- ローカルでどの Field 名を開くかの正本は `club-field`（`field up -d` → 既定 `~hq`）1 か所とし、`DarkNight` は `--field` も `DARK_NIGHT_FIELD_TARGET` も明示指定されていないとき（`pinned_target == None`）、単一の `presence` チャネル上で `Join` の直前に `List`（入力 `{}`、2 秒タイムアウト）を発行する。
- `select_preferred_listed_field` は返却された `fields` のうち正規アドレス検査を通過したエントリから **手元 Field（`owner == ""`、例 `~hq`）** を最優先で選び、手元 Field が無い場合は最初の有効エントリ `fields[0]` を選ぶ。`List` 未対応・空リスト時は同一 `presence` チャネルのまま `~hq` へフォールバックして `Join` する。
- 認可付き外部 Field へ向かうための optional `join_token`（`--field-token` ＞ `DARK_NIGHT_FIELD_TOKEN` ＞ `CLUB_FIELD_JOIN_TOKEN`）は非空時のみ `JoinRequest.join_token` に載せ、設定構造体の `Debug` 出力ではマスクして漏洩を防ぐ。
- 再接続のたびに `presence.List` を再評価し、`JoinReply` で確定した `joined_target` を `FieldBridgeHandle::target_canonical()` および `BunkerLiveApp` の HUD（`Field:~hq`）へ即時反映する。

## やってはいけないこと

- `club-field` ブリッジに旧 `ladyland.tracks` / `.energy` / トップレベル `camera`・`ceiling`・`floor` の互換コードを残さない（SSOT 直行原則）。
- `crates/night-core/Cargo.toml` に `club-field` / `club-unison` / `tokio` を足さない（`night-ffi` の visionOS クロスコンパイル保護）。
- `burst_resonance.rs` / `burst_bridge.rs`（`floor-burst` `:7880` 用プロトコル）のスロット名を書き換えない（`floor-burst` の `clubs/*.kdl` バインディングを壊さない）。
- `vision.light` の `blackout: true` 受信時に `K1` / `K4` ノブ値を `0.0` で上書きしない。
- `.cue` の `seq` に `0` や固定値、あるいは他メンバーの既存 `seq` 以下の番号を送らない。

## Status log

- 2026-12-29: L4 防御監査反映（`mem_1CiUUHMrLzdykKhENDyDdy`, F-17 — `.pulse` の `(bpm, story_beat)` 換算経過時間に `MAX_VALID_STORY_ELAPSED_US = 32_400_000_000`［9 時間、`f32` シェーダ時間の 1 ULP `< 2ms < 8.33ms` @ 120fps］の上限を課す `valid_story_elapsed_us` と `abs_diff` ドリフト判定に統一し、全 BPM 帯での `i64` 減算オーバーフローおよび `f32` 時間精度凍結を防止、あわせて `.cue` `kind <= 64B` 制限を統一）。
