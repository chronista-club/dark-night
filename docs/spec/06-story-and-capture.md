# 06. story.kdl パターン配列再生・LPD8 Partial Override・ライブキャプチャ保存

> **Status**: Active
> **Related**: spec 01 (`docs/spec/01-dark-night.md`), spec 05 (`docs/spec/05-luau-script-patterns.md`), `mem_1Cheargo4MacqAumj39Hhg`, `mem_1CheeeRvF26yr1QkZQp3TF`
> **対象**: `crates/night-core/src/{story,surface,eval,rig}.rs`, `stories/*.kdl`, `crates/dark-night/src/{lib,main}.rs`

## Abstract

`Ladyland` の `Pattern & Story + Partial Override` 思想を `DarkNight` に導入する。
KDL v2 形式の `story.kdl` で「どの時間帯にどの `.luau` パターン・カメラ・ノブオートメーション・パッドイベントを走らせるか」を並べて自動再生でき、再生中に物理 LPD8 ノブやパッドを触ればその瞬間だけ手弾きが上書き（Partial Override）され、`P8`（または `R` キー）で再生中の Story カーブへ滑らかに復帰できる。さらに手元の生演奏をそのまま KDL として記録・即時ループ再生できるライブキャプチャ機構を提供する。

## Motivation

1. **バンド演奏との両立（一人二役でも空間が展開する）**:
   - 演者が鍵盤演奏に集中している間も `story.kdl` が曲構成（Intro → Verse → Drop → Outro）に沿ってパターンとカメラを進行させ、手を伸ばせる瞬間だけ LPD8 で即興アクセントを加えられるようにする。
2. **手弾きの熱量をそのまま資産化（Live Capture → KDL）**:
   - 曲を聴きながら LPD8 で直感的に回したノブのうねりやカメラカットをそのまま人間・AI エージェント可読な `.kdl` ファイルへ書き出し、直後にループ再生したりエディタで微修正したりできるようにする。
3. **ホットリロードと将来の決定論的動画書き出しへの直結**:
   - `.luau` と同様、`story.kdl` も保存と同時に無停止で再読み込みされ、将来 `TimeUs` を固定ステップで進めれば 60fps 動画書き出しにもそのまま同じ `StoryPlayer` を流用できる。

## Scope

### In Scope
- `night-core::story` & `surface`:
  - `StorySpec` KDL v2 パーサ＆シリアライザ（`story "<name>" loop=#true duration=<sec>`、`clip`、`curve`、`event`）
  - エッジ発火型 `StoryPlayer`（再生/一時停止/頭出し、ループ折り返し境界での漏れ・二重発火防止、連続 `curve` 線形補間）
  - `KnobChannel.story_value: Option<f64>` による 3 層優先順位（`手動 LPD8 Override` > `P8 0.35s 指数復帰` > `Story Curve` > `Luau / Blueprint 自動値`）
  - 連続ノブ CC を適応間引きして整形 KDL を生成する `StoryRecorder`
- 同梱ショーケース＆ライブウィンドウ統合:
  - `stories/bunker_session.kdl`（全 4 `.luau` パターン・4 カメラ・ノブスイープ・Blackout→Drop Flash を網羅した 16 秒ループショーケース）
  - CLI `--story <PATH>`（既定 `stories/bunker_session.kdl`）・`--autoplay`・`--capture-out <PATH>`（既定 `stories/captured_latest.kdl`）
  - キー操作：`P`（Story 再生/一時停止）、`Backspace`（頭出し `0.0s`）、`G`（LPD8 ライブキャプチャ開始/停止＆即時ロード）、および `story.kdl` ファイル保存時の無停止ホットリロード

### Out of Scope
- GUI タイムラインシーケンサー画面
- MP4 動画エンコード書き出し（次ステップで実施）

## Requirements

### REQ-M3B-001: `story.kdl` 構文解析とループ境界エッジ発火再生
**Acceptance Criteria:**
- [x] `story` ノードから `clip`（`at`, `pattern`, `camera`, `cue`）、`curve`（`knob`, `start`, `end`, `from`, `to`）、`event`（`at`, `pad` または `knob`+`value`）を `NaN`/不正値耐性付きでパースできる。
- [x] `StoryPlayer` は `at = 0.0` の初回発火および `loop=#true` 折り返し境界（例: `15.9s -> 0.2s`）を跨いだ際にも、各 `clip` / `event` を漏れ・二重発火なく正確に 1 回ずつ発火させる。

### REQ-M3B-002: Story オートメーションと手動 LPD8 Partial Override の無競合融合
**Acceptance Criteria:**
- [x] `StoryPlayer` の `curve` は `KnobChannel.overridden` を `true` に汚さずに `story_value` を更新し（LPD8 `P8` アンバー LED が誤点灯しない）、`blend_knob_channel` および標準評価に反映される。
- [x] Story 再生中に物理 LPD8 ノブを回すと手動値が優先され、`P8 (ReleaseOverrides)` を押すと `0.35s` の時定数で進行中の Story カーブ上へ滑らかに復帰する。

### REQ-M3B-003: LPD8 ライブキャプチャ記録と KDL 往復再現
**Acceptance Criteria:**
- [x] `StoryRecorder` で記録したパターン切替・パッド打鍵・連続ノブ操作を `to_kdl_string()` で書き出し、再度 `StorySpec::parse_kdl` で読み込んで `StoryPlayer` で再生すると記録したカメラ・パッド・ノブ軌跡が再現される。

### REQ-M3B-004: 実機ライブウィンドウでの Story 再生・ホットリロード・キャプチャ確認
**Acceptance Criteria:**
- [x] `cargo run --release -p dark-night` 起動中、`P` キーで `stories/bunker_session.kdl` の自動展開が走り、上から LPD8 で Partial Override でき、`G` キーで手弾き操作をキャプチャ保存してそのままループ再生できる（`mem_1CheeeRvF26yr1QkZQp3TF` にて実機確認完了）。

## Status log

- 2026-12-03: 初版作成（`mem_1CheeeRvF26yr1QkZQp3TF` に基づく `story.kdl` 再生＆ライブキャプチャ仕様）。
