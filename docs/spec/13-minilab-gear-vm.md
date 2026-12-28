# 13. Arturia MiniLab mkII Gear VM・空間コントロールパッチ・シン・Main Window コンソール UI（Slice 1–3）

> **Status**: Active（Status log 参照）
> **Related**: spec 03, spec 11, spec 12, `mem_1CiTQercLpu5Vex4Qt4WcC`, `mem_1CiTW5x8kkWUp2iakRwvLG`, `mem_1CiTf3rTgYN4iLy6BPbxYm`, `mem_1CiU2EBX8fuNAidHsNn31x`, `chronista-club/lnx` PR #84 (`lnx/docs/spec/08-minilab-gear-vm.md`)
> **対象**: `crates/night-core/src/minilab_vm.rs`（`lnx_gear::minilab` re-export）, `crates/night-core/src/lpd8_midi.rs`（`Rgb8 = lnx_gear::Rgb`）, `crates/night-core/src/control_patch.rs`, `crates/night-core/src/rig.rs`, `crates/night-ffi/src/lib.rs`, `crates/dark-night/src/lnx_bridge.rs`, `macos/Sources/DarkNightMacKit/`

## Abstract

`DarkNight` のメインハードウェアコントローラとして **Arturia MiniLab mkII** を双方向開通させるため、外部 MIDI 機器ごとの独自操作・SysEx 仕様を吸収する純粋仮想マシン（**クッション①: Gear VM**）と、正規化操作イベントを空間演奏操作へ結線する機種非依存レイヤ（**クッション②: Space Control Patch**）を導入する。

## Motivation

- 従来の `night-core` は `Lpd8Knob`（8 ノブ）と `Lpd8Pad`（8 パッド）を直接空間状態に焼き込んでおり、無限回転エンコーダ（Relative / Absolute 混在・プッシュクリック付き 16 基）、2 バンク 16 パッド（離散 8 色 LED SysEx）、非対称タッチストリップ（バネ復帰 `Pitch` / 位置保持 `Mod`）、25 鍵（`Oct±` シフト付き）を持つ **Arturia MiniLab mkII** や将来の対応 MIDI 機種を素直に扱えなかった。
- 実機 MiniLab mkII（FW `2.1.1`）の `lnx` 非破壊プローブにより、工場出荷（Memory 8）時点で **Encoder 1 (`CC 112`) と Encoder 9 (`CC 114`) が Relative #1 (`opt=0x01`)、残り 14 基が Absolute (`opt=0x00`)、Pad 1..8 が ch10 Note `36..43`、Pad 9..16 が Switched CC `22..29`** で動作することが実証された。これを推測や単純な `val / 127.0` で処理すると Encoder 1 / 9 が中央付近に張り付く致命的バグが生じる。
- `lnx` リポジトリの `lnx-gear` クレートで他アプリとも共有できるよう、OS・通信・タイマー依存ゼロの純粋計算境界として Gear VM を切り出し、状態遷移と SysEx ビット安全性を Quint / Lean 4 で形式検証する。

## Scope

### In Scope (Slice 1–3)

- **Spec-First Formal（Slice 3 で `chronista-club/lnx` 正本へ昇格済み）**:
  - `lnx/formal/quint/minilab_vm.qnt`: Relative エンコーダの値飛び不在、`Oct -2` 低音域押鍵時の ch10 パッド誤爆不在、メモリリコール・再アタッチ・リース解放時の保持ノート全解放と 16 パッド LED 再同期、`Quiesce` 時の全消灯を検査する状態機械モデルと比較モード（`ok` / `ng`）。
  - `lnx/formal/lean/MiniLabCore.lean`: Arturia Pad LED SysEx (`F0 00 20 6B 7F 42 02 00 10 7n cc F7`) の MIDI 1.0 7-bit 境界安全性・単射性、論理 RGB → MiniLab 8 色パレット量子化の全射性・無音閾値、Relative #1 エンコーダ積分境界の構成的ゼロ公理証明（17 定理、反例定理込み）。
- **クッション① `lnx_gear::minilab`（`night_core::minilab_vm` から re-export する I/O ゼロ純粋層）**:
  - Working Memory 読み取り SysEx (`01 00 <param> <ctrl>`) 生成と応答 (`02 00 <param> <ctrl> <val>`) の自動学習（本体 Flash 書き込みゼロ）。
  - 16 エンコーダ（Relative #1/#2/#3 および Absolute の自動判別、Push Click `1`/`9`、`Shift + 1/9` [`ctrl 0x32`=`CC 7`, `ctrl 0x35`=`CC 116`]）、2 バンク 16 パッド（Note & Switched CC）、Pitch/Mod ストリップ、25 鍵 `(channel, note)` 発音追跡、16 パッド差分 8 色 LED SysEx 生成、`Quiesce` 全消灯バッチ & セッション完全初期化（`quiesce` / `reset_session` / メモリリコール `0x05` 時の保持ノート `KeyOff` および非ゼロ `PitchBend(0.0)` 復帰排出は Rust 実装・単体テストで保証）。
- **クッション② `night_core::control_patch`（機種非依存パッチ）**:
  - 正規化 `GearControlEvent` から空間演奏アクション（8 コア空間軸、シェーダ / パターン操作、4 カメラ、Blackout、Flash、Cue、ReleaseOverrides、Bank 2 による 8 Luau パターン即時切替、25 鍵による空間アクセント / カメラ・パターン演奏）への変換、および既存 AKAI LPD8 mk2 の完全後方互換。
- **`lnx` (`nativeMIDI: true`) 双方向リンク**:
  - macOS `DarkNight.app`（`DarkNightLnxLink.swift` + `CNightFFI`）および Rust CLI（`crates/dark-night/src/lnx_bridge.rs`）で `minilab` / `lpd8` のリース認可済み仮想ポート（`Lnx/dark-night/<lease_token>/...`）のみを入出力し、`SendMidi` でパッド LED をリアルタイム点灯させ、`Quiesce` / アプリ終了時に消灯・クリーン切断する。

- **案β＋配置A メインウィンドウ統合（Slice 2 & Slice 2.1）**:
  - `Compose` ステージ上部の **16:9 生 Metal EDR 3D Field ライブ投影ペイン ＋ 112灯（14×8）天井リグ空間俯瞰ストリップ**（`night-core` 実評価のセル輝度・色とカメラ/パターン/出力テレメトリ）と、`CUEdgeShell` `downEdge` の **Arturia MiniLab mkII (Black Edition 1:1 比率) コンソールドック**（25鍵の展開 ⇔ スリム Deck 折りたたみトグル付き、実機操作 ⇄ 画面操作 ⇄ 実機 16 パッド LED ⇄ `~hq` `vision.*` の双方向同期）。
- **`lnx-gear` 正本昇格と重複解消（Slice 3）**:
  - 実機検証・形式検証済みのクッション①（`MiniLabVm` と `Rgb` / `Rgb8` 型、および Lean 4 / Quint 形式モデル）を `chronista-club/lnx`（`crates/lnx-gear/src/minilab.rs`, `lnx/formal/{lean,quint}`）へ昇格し、`dark-night` 側は OS・通信依存ゼロのまま `lnx-gear` クレートを直接参照してローカル重複実装・重複証明を解消する。

### Out of Scope

- MiniLab mkII 以外の次期対応 MIDI コントローラ（Keystage / ROTO-CONTROL 等）の `SpaceControlPatch` 拡張マッピング（今後 `lnx-gear` 上の別機種 Gear VM とクッション②の結線として段階追加）。

## Requirements

### REQ-MLAB-001: `lnx` リース境界の厳守と Working Memory 非破壊学習

**Acceptance Criteria:**
- [ ] 物理 CoreMIDI ポートを一切直接開かず、`lnx-server` がリース認可した `Lnx/dark-night/<lease_token>/...` 仮想ポートのみを購読し、SysEx / MIDI 出力はすべて `SendMidi` RPC 経由で行う。
- [ ] 本体不揮発 Flash メモリへの書き込みコマンドを送出せず、Working Memory (`0x00`) の読み取り (`cmd = 0x01`) と LED レジスタ (`param = 0x10`, `ctrl = 0x70..0x7F`) 更新 (`cmd = 0x02`) のみを行う。
- [ ] `Quiesce` 受信時およびアプリ終了時は、パッド LED 全消灯フレームを送出して仮想ポート購読を閉じ、速やかに `Quiesced` / セッション `close()` を行う。

### REQ-MLAB-002: MiniLab mkII 独自操作の吸収と形式検証された不変条件

**Acceptance Criteria:**
- [ ] Encoder 1..16 の各モード（Absolute `0x00` / Relative #1 `0x01` [64基準] / Relative #2 `0x02` [2の補数] / Relative #3 `0x03` [16基準]）を Working Memory 応答および既定プロファイル（Enc 1=`CC 112` Rel1, Enc 9=`CC 114` Rel1, 他14基=Abs）に従って正しく解釈し、値飛びを起こさない。
- [ ] Pad 1..8（ch10 Note `36..43`）と 25 鍵（ch1 Note）が同一ノート番号帯（`Oct -2` 時）でもチャンネル分離により衝突しない。
- [ ] 複数オクターブに跨がる重ね押鍵時の `(channel, note)` 個別追跡、およびメモリリコール・リース `Quiesce`・切断再アタッチ時に、発音中ピッチと押下ラッチが必ず解放され孤児 Note-Off が残らない（物理押鍵中の `Oct±` ボタン操作に対する同一発音ピッチの `NoteOff` 送出自体は MiniLab mkII 本体ファームウェアが担う）。
- [ ] 論理 `Rgb8` から MiniLab 8 色パレット（`0x00, 0x01, 0x04, 0x05, 0x10, 0x11, 0x14, 0x7F`）へ決定的に量子化され、Bank 1 (`0x70..0x77`) と Bank 2 (`0x78..0x7F`) の全 16 パッド LED が差分更新（メモリリコール時は全再送）される。
- [ ] 昇格先 `chronista-club/lnx` において `bun formal/quint/check.ts` および `bun formal/lean/check.ts` がゼロ公理・比較モード反例検証込みで PASS し、`dark-night` 側では `night_core::minilab_vm` と `night_core::Rgb8` が `lnx_gear` 正本型の単一 SSOT re-export（ローカル重複ゼロ・`visionOS` `-Z build-std` 純粋境界維持）であることがテスト検証される。

### REQ-MLAB-003: 機種非依存 `SpaceControlPatch` と空間双方向共鳴

**Acceptance Criteria:**
- [ ] MiniLab mkII の上段 Encoders 1..8 で空間コア 8 軸（`CeilingIntensity` .. `MasterDimmer`）が連続制御（Relative は現在値へのスムーズな加算、Absolute は正規化値反映）され、`club-field` (`vision.light`) へ双方向配信される。
- [ ] Bank 1 (`Pads 1..8`) で `Camera 1..4`・`Blackout`・`Flash`・`SendCue`・`ReleaseOverrides` が動作し、Bank 2 (`Pads 9..16`) で同梱 Luau パターン `1..8` が切り替わり、選択中のカメラおよびアクティブなパターンに対応するパッド LED が点灯する。
- [ ] Encoder 1 Push (`CC 113`) で `ReleaseOverrides`、Encoder 9 Push (`CC 115`) で次パターン送り、`Pitch` ストリップで**光のテンション・ベンド**（上＝HDR ブラインダー増光スウェル＋クールホワイト〜氷青への色温度シフト、下＝ダッキング減光＋ウォームアンバーへの色温度シフト、指を離すと元のノブ設定値を汚さず無傷で復帰）、`Mod` (`CC 1`) で床面反射・霧表現、25 鍵で空間フラッシュ/リグ演奏アクセントが機能し、既存 AKAI LPD8 mk2 も変わらず動作する。

### REQ-MLAB-004: 案β＋配置A（上部 3D Field ライブ投影 ＆ 112 灯空間俯瞰ストリップ ＋ `downEdge` MiniLab mkII コンソール UI）双方向統合

**Acceptance Criteria:**
- [ ] `Compose` ステージ上部の俯瞰ストリップ（配置A）に、左側の **16:9 生 Metal EDR 3D Field ライブ投影ペイン**（オンデマンド＋動作中 30fps、完全静止時は描画負荷ゼロ、ワンクリック開閉トグル ＆ `Play` フル画面展開導線付き）と中央の `night-core` 評価 **112 灯（`14 × 8`）天井リグ sRGB 俯瞰マトリクス**、右側のカメラ／Luau パターン切替テレメトリを並べて表示する。
- [ ] `CUEdgeShell` の `downEdge`（`downEdgeSpan: .center`）に Arturia MiniLab mkII (Black Edition) 1:1 構成（左 `Shift` / `Pad 1-8/9-16` / `Oct -` / `Oct +` + `Pitch` / `Mod` ストリップ、右 `2×8` エンコーダ + `1×8` RGB パッド、下部 `25鍵` スリム鍵盤）を表示し、ワンクリックで「25鍵フル表示 ⇔ 25鍵を畳んだスリム Deck」およびドック最小化を切り替えられる。
- [ ] 実機 MiniLab mkII の押鍵（`KeyOn`/`KeyOff`）・`Pitch`/`Mod` ストリップ・パッドバンク操作・エンコーダ回転が画面コンソール・3D Field 投影ペイン・112灯俯瞰にリアルタイム反映され、画面コンソール上のマウス操作も同一エンジン経路を通って空間状態・実機 16 パッド LED・および `club-field` 共有 slot（カメラ → `vision.camera`、`Ceiling`（送出時は `Pitch` テンション倍率を乗算、受信 `DarkNight` ピア側はノブ範囲 `0.25..4.75` にクランプ適用）/ `Density` / `Accent` / `Floor`（`Mod` ストリップ・25鍵アクセント含む）× `MasterDimmer` と `Blackout` / `Release` → `vision.light`、Cue → `.cue`；`ColorTemperature` / `CameraOrbit` / `ResonanceBlend`・Luau パターン選択・モメンタリ Flash はローカル空間エンジン／3D Field 投影／112灯俯瞰 ＆ 実機パッド LED）を更新する（`REQ-WIN-005` カラー絵文字ゼロ維持）。

## Status log

- 2026-12-28: Slice 1–2.1 Active（`mem_1CiTQercLpu5Vex4Qt4WcC`, `mem_1CiTW5x8kkWUp2iakRwvLG`, `mem_1CiTf3rTgYN4iLy6BPbxYm` — 実機 FW `2.1.1` 双方向開通、案β＋配置A コンソール＆3D投影、`Pitch` 光のテンション・ベンド実機確認完了）。
- 2026-12-28: Slice 3 完了（`mem_1CiU2EBX8fuNAidHsNn31x` — クッション① `MiniLabVm` と Lean 4 / Quint 形式モデルを `chronista-club/lnx` PR #84 `lnx-gear` へ昇格し、`night-core` からの正本 re-export に統合）。
