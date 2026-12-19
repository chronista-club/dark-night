# 11. `club-field` FieldSlave 双方向共鳴 設計

> **Status**: Active
> **Related**: spec 11 (`docs/spec/11-club-field-resonance.md`), design 04 (`docs/design/04-floor-burst-resonance.md`), design 10 (`docs/design/10-standalone-demo-and-i18n.md`), `mem_1Ci8fp9GP8m7ArbhDKgPJd`, `mem_1Ci8fi2Qxccmv5pxCt61hn`
> **対象**: `crates/night-core/src/{field_resonance,demo,locale,burst_resonance}.rs`, `crates/dark-night/src/{field_bridge,main}.rs`, `Cargo.toml`

## Abstract

`floor-burst` ブリッジ（design 04）と同じ「純粋バッファ（`night-core`）＋ 専用スレッドの非同期ブリッジ（`dark-night`）」の二層で `club-field` を扱う。`club-field` クレートへの依存は `dark-night` だけが持ち、`night-core` は slot の `(slot, rev, payload bytes)` しか知らない。

## Architecture

```mermaid
flowchart LR
    subgraph LL["Ladyland (Swift)"]
        LLSlave["FieldLink<br/>ConnectedSlave"]
    end

    subgraph FD["fieldd  [::1]:7879"]
        Studio["Field #studio<br/>(Origin: rev per slot)"]
    end

    subgraph DN["dark-night (macOS)"]
        subgraph Thread["thread dark-night-field (current_thread tokio)"]
            Slave["FieldSlave<br/>join / snapshot / changed / set_bytes / leave"]
            Tracker["OutboundSurfaceTracker<br/>(with_cue_baseline)"]
        end
        Buf["Arc&lt;Mutex&lt;Option&lt;FieldResonanceBuffer&gt;&gt;&gt;"]
        App["BunkerLiveApp<br/>resolve_effective_resonance_with_field<br/>format_localized_hud_title_with_field"]
        Burst["burst_bridge<br/>floor-burst 127.0.0.1:7880"]
    end

    LLSlave -- "Set ladyland.tracks / .pulse / .energy / .cue" --> Studio
    Studio -- "feed: Update" --> Slave
    Slave -- "apply_snapshot_slots / apply_slot_update" --> Buf
    Buf -- "sample_at(local_now)" --> App
    Burst --> App
    App -- "publish_surface (watch)" --> Tracker
    Tracker -- "camera / ceiling / floor / .cue (compact JSON)" --> Slave
    Slave -- "Set" --> Studio
    Studio -- "feed: Update" --> LLSlave
```

### 依存境界

| crate | `club-field` | `tokio` | 役割 |
|---|---|---|---|
| `night-core` | ✗ | ✗ | `ClubFieldTarget` / `FieldResonanceBuffer` / 調停 / HUD（純粋） |
| `night-ffi` | ✗ | ✗ | visionOS `-Z build-std` 対象。`night-core` だけをリンク |
| `dark-night` | ✓ | ✓ | `field_bridge`（`FieldSlave`）と `main.rs` 統合 |

`club-field` の `[lib] name = "field"` だが、ワークスペース `Cargo.toml` で `club-field = { package = "club-field", git, rev }` と書くことで extern 名を `club_field` に揃えている（rev は `nightly` の確定 SHA を固定）。

## Design Decisions

### 時計ドメイン: `playhead_time_us = local_now`

`floor-burst` は PCM のサーバ時計へ playhead を寄せるが、`club-field` の slot は時刻を持たない（変動駆動、`at_time_us` ラッパ無し）。そこで `FieldResonanceBuffer::sample_at` は playhead を常に `local_now_us`（`boot_instant` からの経過）とする。パッドの `Flash` / `ReleaseOverrides`（`burst_bridge.playhead_at` は未接続時 `local_now` を返す）、`cue_at_time_us`（受信時刻）と同じ時計になり、60–120fps のフレームで滑らかに進む。

テンポ位相は `time_origin_us` に載せる。`story_beat` を `implied_origin = local_now − round(story_beat × 60e6 / bpm)` に換算し、次のときだけ再アンカーする:

- 初回（起点がまだ無い）
- 再生開始の遷移（`playing: false → true`）
- BPM 変化
- 現在の起点との差が 25ms 超（シーク）

`Ladyland` は `story_beat` を約 100ms ごとに更新するため、受信遅延のゆらぎで毎回アンカーし直すと拍頭が震える。25ms の許容幅でそれを吸収する。停止中・BPM 無効時は `time_origin_us = 0`。

### 入場 snapshot の過去 `.cue` を発火させない

`Join` 応答の snapshot には、10 分前の `.cue` も最新値として残っている。これをそのまま流すと入場した瞬間にバンカーがドロップする。`apply_snapshot_slots` は `.cue` についてだけ `rev`（と `seq`）をベースラインとして記録し、`live_cue` を立てない。以後 `rev` がベースラインを超えた更新だけが発火する。

`club-field` の feed は応答より先に `Update` を届けることがある（protocol.rs のコメント）。`rev` 単調性で合流させるので、どちらが先に来ても二重適用・巻き戻りは起きない。

### 自分の echo を無視する

`Slave::set_bytes` は確定した変動を手元にも合流させ、`changed()` にも現れる。`.cue` は `Ladyland` と `DarkNight` が同じ slot を共有するため、`label = "dark-night"` の `.cue` は `rev` だけ進めて発火させない（ローカルでは押した瞬間にすでに光っている）。`seq` は書き手ごとの通し番号で共有空間では単調でないため、ゲートには使わず `rev` で判定する。

### `.energy` を減衰させない／`ladyland.tracks` フォールバック

`floor-burst` 経路は 200ms ホールド後に指数減衰をかける（サーバが一定周期で送るため、途絶 = 無音）。`Ladyland` の `.energy` は変動時のみ送られ、無音へ向かう減衰も `Ladyland` 自身が `0.0` まで送る。ここで減衰をかけると「変化の無い持続音」が勝手に消えるので、最新値を保持する。`.energy` が未設定で `ladyland.tracks` だけがある場合は `peak = max(level)`、`rms = sqrt(mean(level²))` で代用する。

### 優先調停

```text
floor-burst（connected && !disabled）
  ＞ club-field（connected && !disabled && has_musical_signal）
  ＞ Demo:124BPM（demo_enabled）
  ＞ 無音待機
```

`has_musical_signal` は `.energy` / `.pulse` / `ladyland.tracks` / ライブ `.cue` のどれか 1 つ。空の常駐 `fieldd` に `DarkNight` だけが入っている（`camera` 等の自分の slot しか無い）状態は「信号なし」で、Demo に譲る。HUD はこのとき `Field:#studio+Demo:124BPM` と出し、接続していることとデモが鳴っていることを同時に示す。

`LiveResonanceSources::active_source()` を HUD（`demo_active`）と共鳴サンプルの両方が使うので、表示と実際の音源がずれない。

### ブリッジのライフサイクル

```mermaid
stateDiagram-v2
    [*] --> Joining
    Joining --> Session: join OK → snapshot 反映 → Connected
    Joining --> Waiting: join 失敗（初回だけ 1 行ログ）
    Waiting --> Joining: retry_delay（既定 5s）
    Session --> Leaving: feed 終了 / set 失敗
    Leaving --> Waiting: leave（≤300ms）→ Disconnected
    Joining --> [*]: shutdown
    Waiting --> [*]: shutdown
    Session --> [*]: shutdown → leave（≤300ms）
```

- すべての待ち（`join` / `sleep` / `changed` / `set_bytes` / コアレス待機）は `shutdown_rx.changed()` と `select!` するので、`Drop` は即座にループを抜け、`leave()` の 300ms 上限 + join で 450ms 以内に終わる。
- 切断時は共有バッファを `None` に戻し、`sample_resonance` は無音待機（`playhead = local_now`）を返す。

## やってはいけないこと

- `crates/night-core/Cargo.toml` に `club-field` / `club-unison` / `tokio` を足さない（`night-ffi` の visionOS クロスコンパイルが壊れる）。
- `burst_bridge.rs` とそのテストを置き換えない。`floor-burst` は最優先の音源として共存させる。
- 入場 snapshot の `.cue` を `apply_slot_update` に流さない（入場ドロップ事故）。
- `.energy` に `floor-burst` の減衰をかけない。
- `@local` などの予約語を増やさない（手元は `#<name>` の省略形で表す）。
- 送出 payload を pretty JSON にしない。`club-field` はバイト列をそのまま正本にするので、compact JSON（`serde_json::to_vec`）で `Ladyland` 側と同じ形に揃える。
