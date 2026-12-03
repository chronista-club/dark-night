# 06. story.kdl シーケンス再生 × 3層ノブ調停 × StoryRecorder 設計

> **Status**: Active
> **Related**: spec 06 (`docs/spec/06-story-and-capture.md`), `mem_1Cheargo4MacqAumj39Hhg`, `mem_1CheeeRvF26yr1QkZQp3TF`
> **対象**: `crates/night-core/src/{story,surface,eval,rig}.rs`, `stories/bunker_session.kdl`, `crates/dark-night/src/{lib,main}.rs`

## Abstract

`StorySpec`・`StoryPlayer`・`StoryRecorder` をすべて I/O 非依存の `night-core::story` 純粋層に実装する。
Story オートメーションが物理 LPD8 ノブの `overridden` フラグと衝突しないよう、`KnobChannel` に第 2 の自動値レーン `story_value: Option<f64>` を設け、**「手動 LPD8 > P8 指数減衰ブレンド > Story カーブ > Luau パターン自律式」** の 4 段調停を一箇所の純粋関数で解決する。

## Architecture

```mermaid
flowchart LR
    Kdl["stories/*.kdl<br/>(Hot-Reloadable)"] --> Parser["StorySpec::parse_kdl"]
    Parser --> Player["StoryPlayer<br/>(Edge Clips/Events + Curves)"]
    Player -->|"pattern / camera / pad"| App["BunkerLiveApp"]
    Player -->|"story_value (non-overriding)"| Surface["ControlSurfaceState"]
    Lpd8["LPD8 / Keyboard<br/>(Manual Touch)"] -->|"overridden = true"| Surface
    Lpd8 -->|"when [REC] active"| Rec["StoryRecorder"]
    Rec -->|"to_kdl_string()"| Kdl
    Surface -->|"blend_knob_channel"| Luau["night-script (Luau)"]
```

## Data Model & Priority Rules

### 1. KDL v2 スキーマ (`crates/night-core/src/story.rs`)
```kdl
story "bunker-session" loop=#true duration=16.0 {
    clip at=0.0  pattern="01_bunker_breathe"  camera="wide"
    clip at=4.0  pattern="02_tunnel_chase"    camera="low-grid"
    clip at=8.0  pattern="03_radial_ripple"   camera="silhouette" cue="drop"
    clip at=12.0 pattern="04_spectrum_matrix" camera="closeup"

    curve knob=1 start=0.0 end=4.0 from=0.25 to=0.88
    event at=8.0 pad="flash"
}
```
- `duration`: 明示省略時は内部の最大 `at` / `end` 時刻（最低 `1.0s`）から自動導出。
- カメラ指定は名前（`"wide"`, `"low-grid"`, `"silhouette"`, `"closeup"`）または番号（`"1"`..`"4"`）の両方を受容する。

### 2. ノブ優先順位調停（`KnobChannel.story_value`）
各ノブチャンネル（`K1`..`K8`）は以下の優先順位で単一の値に解決される：
1. **`overridden == true`（人間が物理 LPD8 / キーで操作中）**: `channel.value` を使用（`P8` アンバー LED 点灯）。
2. **`released_from == Some((manual_from, released_at))`（`P8` を押した直後）**: `manual_from` から下位ターゲット（`story_value` があればそのマップ値、無ければ Luau の `auto_val`）へ `0.35s` 時定数で滑らかに指数補間。
3. **`story_value == Some(sv)`（Story の `curve` または `event knob=...` が有効）**: `sv`（`0.0..=1.0`）を `[manual_min, manual_max]` にマップして使用（`overridden` は `false` のままなので `P8` LED は誤点灯しない）。
4. **上記すべて無し**: Luau スクリプトの `auto_val`（スクリプト OFF 時は Blueprint 初期値）を使用。

Story が停止（または該当時間帯に `curve` が存在しないノブで次のループ先頭にリセット）した際は `clear_story_values()` で `story_value = None` に戻す。

### 3. `StoryRecorder` の間引き規則
- 物理 MIDI CC は秒間 100 発以上届くため、同一ノブの連続サンプルは「前回記録点から `>= 50ms` 経過かつ値変化 `>= 0.005`（または方向転換・停止点）」で折れ線 `curve` 区間に圧縮する。これにより 16 秒のフリーハンド演奏でも数十行の美しい KDL が出力される。

## やってはいけない

- **Story の `curve` 更新で `surface.turn_knob(...)` を呼ばない**: `turn_knob` は人間の手動操作用（`overridden = true` になり `P8` LED が点灯し、さらに人間の操作と区別がつかなくなる）であるため、Story からは必ず `set_story_knob` / `clear_story_knobs` を使う。
- **`clip` のカメラやパターンを毎フレーム連続で上書きし続けない**: `clip` は `at` を跨いだ瞬間（遷移エッジ）で 1 回だけ発火させる。毎フレーム強制すると、再生中に人間が `P1`〜`P4` や `Tab` で一時的にカメラ・パターンを切り替えても次フレームで引き戻されてしまう。
- **ループ折り返しフレーム（`prev_pos > cur_pos`）で末尾イベントや `at = 0.0` イベントを取りこぼさない**: `cycle > prev_cycle` のときは `[prev_pos, duration)` と `[0.0, cur_pos]` の 2 区間を順番に走査する（複数周ジャンプ時は最新周の `[0.0, cur_pos]` のみ発火させイベント洪水も防ぐ）。

## Status log

- 2026-12-03: 初版作成（`story.kdl` エッジ再生・`story_value` 調停・`StoryRecorder` 設計）。
