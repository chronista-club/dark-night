# 07. Slang プロシージャルシェーダ連動 (`customParams`)・拡充パターン集・決定論的 MP4 動画書き出し

> **Status**: Active
> **Related**: spec 02 (`docs/spec/02-bunker-metal-renderer.md`), spec 05 (`docs/spec/05-luau-script-patterns.md`), spec 06 (`docs/spec/06-story-and-capture.md`), `mem_1Cheargo4MacqAumj39Hhg`, `mem_1Chei4L2oBseVaK75qKouP`
> **対象**: `shaders/bunker_scene.slang`, `patterns/05..08*.luau`, `stories/showcase_32s.kdl`, `crates/night-rhi/src/metal.rs`, `crates/dark-night/src/{video_export,lib,main}.rs`

## Abstract

`SceneRigState.custom_params`（`rig:set_custom(1..24, value)`）を [bunker_scene.slang](../../shaders/bunker_scene.slang) のフラグメントシェーダへ正式結線し、112 枚セル単位の発光制御に加えて、各天井パネル内部のルーバー走査線・プラズマ揺らぎ、湿潤コンクリート床の音響リップル、地下空間を切り裂くボリューメトリック・レーザーカーテン、水平スリット＆モノリス輪郭ブーストを Luau スクリプトと LPD8 ノブから自在に駆動できるようにする。
あわせて全 8 種の `.luau` パターンと、真っ暗な地下の静寂から一筋の光が立ち上がり全機能を展開する 32 秒構成のショーケースストーリー `stories/showcase_32s.kdl` を同梱し、Metal 60fps 固定タイムステップ → `ffmpeg` パイプによる決定論的 MP4 動画書き出し（`--record <MP4>`）を実現する。

## Motivation

1. **セル単位 × ピクセル単位の二層空間表現**:
   - `14×8` パネルの巨視的なチェイスや波紋だけでなく、パネル内部の繊細な走査線・プラズマ模様や床面水紋・空間光幕を組み合わせることで、ビルド不要の `.luau` 編集だけで空間の質感そのものを変容させる。
2. **暗闇から覚醒する 32 秒の物語構成**:
   - 従来の 16 秒では駆け足だった全機能（微光スリットからの覚醒、Origin 5 色呼吸、チェイス＆走査線、床リップル＆波紋、カメラ周回、Blackout からの Drop Flash、レーザーカーテン＆スペクトラム）を 2 倍の 32 秒尺でドラマチックに魅せる。
3. **コマ落ちゼロの決定論的 60fps 動画書き出し**:
   - 画面キャプチャのフレームドロップや OS 通知の映り込みに左右されず、`TimeUs` を `1 / fps` ずつ正確に刻んで Metal GPU でオフスクリーン描画し、高品位な H.264 MP4 をワンコマンドで再現性 100% で出力する。

## Scope

### In Scope
- `shaders/bunker_scene.slang` の `gRig.customParams` 結線（全パラメータ `0.0` 時は従来描画と完全互換）:
  - `custom 1..4`: パネル内ルーバー走査線（強度・周波数・位相）＆ サブパネル・プラズマ揺らぎ
  - `custom 5..8`: 湿潤コンクリート床の同心音響リップル（強度・位相）＆ ボリューメトリック・ライトカーテン（強度・スイープ位相）
  - `custom 9..10`: 奥壁ホライゾンスリット拡張ブースト ＆ モノリス輪郭リム発光ブースト
- 新規同梱パターン（`patterns/05..08*.luau`）と 32 秒ショーケースストーリー `stories/showcase_32s.kdl`
- `night-rhi::metal::MetalBunkerRenderer::render_rgba8_frame_with_rig_into`（フレーム間バッファ再利用によるゼロ再確保リードバック）
- `dark-night::video_export` ＆ CLI `--record <PATH>` / `--fps <u32>`（既定 `60`）/ `--record-duration <f64>`（省略時は `StorySpec.duration_sec`）

### Out of Scope
- Node Graph GUI エディタ
- 音声トラック mux（映像ストリーム単体の MP4 出力に特化）

## Requirements

### REQ-M3C-001: Slang `customParams` シェーダ模様連動と後方互換性
**Acceptance Criteria:**
- [x] `shaders/bunker_scene.slang` が `slangc -target metal` で警告・エラーなくコンパイルでき、`customParams` がすべて `0.0` のときは従来パターンと同じ基準描画を保ち、`customParams` 非ゼロ時にはパネル内模様・床リップル・空間光幕・スリット変化が GPU 描画結果に反映される。

### REQ-M3C-002: 拡充 8 パターンと暗転開幕 32 秒ショーケースストーリー
**Acceptance Criteria:**
- [x] `patterns/` の全 8 `.luau` パターンがロード・評価でき、`stories/showcase_32s.kdl`（`duration=32.0`）が暗闇に近い開幕（`t = 0.0s` 低輝度）から中盤・終盤クライマックス（高輝度展開・Drop Flash）を経て余韻へ収束する。

### REQ-M3C-003: 決定論的 Metal オフスクリーン → `ffmpeg` MP4 動画書き出し
**Acceptance Criteria:**
- [x] `--record <out.mp4>`（および `export_story_mp4` API）が固定 `TimeUs` ステップで `StoryPlayer` と `PatternBank` を駆動し、有効な MP4 動画ファイルを生成できる。
- [x] 生成された 32 秒サンプル動画および実機ウィンドウでの新規パターン表示を目視確認できる（`mem_1Chei4L2oBseVaK75qKouP` にて確認・SNS 共有完了）。

## Status log

- 2026-12-03: 初版作成（`mem_1Chei4L2oBseVaK75qKouP` に基づく Slang シェーダ模様連動・拡充パターン・32秒動画書き出し仕様）。
