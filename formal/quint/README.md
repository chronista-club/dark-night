# Quint 状態機械モデル検査 (`formal/quint/`)

Arturia MiniLab mkII の仮想マシン層（クッション①: `night_core::minilab_vm`）における状態遷移と、`lnx` リース境界（`Quiesce` / 再接続）の不変条件を検査します。

## 1. 実行コマンドと合格条件

```sh
bun formal/quint/check.ts
```

- `@informalsystems/quint@0.33.1` を使用（`SAMPLES` / `STEPS` / `SEED` 環境変数で上書き可能）。
- 合格条件:
  - 全 6 モジュール × 7 シナリオ（計 42 シナリオ）が `passing`。
  - 全 6 モジュール × 5 不変条件（計 30 チェック）が期待表どおり `minilabCurrent` で全て `ok`（`No violation found`）、設計規則を 1 つずつ外した比較モード（`ignoreRelativeMode`, `mergePadAndKeyChannels`, `skipMemoryRecallResync`, `skipQuiesceFlush`, `naive`）で対応する不変条件のみが明示的な **`ng`（`Invariant violated` & exit 1）** となること。

## 2. 実装との対応表

| Quint 定義 / 比較モード | 対応する不変条件 | 実コードの対応箇所 |
|---|---|---|
| `applyRelEncoderTick` / `ignoreRelativeMode` | `relativeEncoderNoAbsoluteJump` | `crates/night-core/src/minilab_vm.rs` — `MiniLabVm::decode_cc` (`MiniLabEncoderMode::decode_relative_ticks`) |
| `applyNoteOn` / `mergePadAndKeyChannels` | `keyboardNeverFiresPad` | `crates/night-core/src/minilab_vm.rs` — `MiniLabVm::resolve_note_pad` / `MiniLabVm::decode_note_on` (`PadSlotConfig::fixed_channel` による ch10 パッドと ch1 25鍵の分離) |
| `applyMemoryRecall` / `skipMemoryRecallResync` | `memoryRecallKeepsSync` | `crates/night-core/src/minilab_vm.rs` — `MiniLabVm::handle_sysex_frame` (`CMD_MEMORY_RECALL` 時の `drain_active_notes` + `invalidate_led_shadow`) |
| `applyQuiesce` / `skipQuiesceFlush` | `quiesceClearsHardware` | `crates/night-core/src/minilab_vm.rs` — `MiniLabVm::quiesce` (16 パッド `Off` SysEx バッチ生成と残存 `KeyOff` 排出) |
| `applyReattach` | セッション再アタッチ初期化 | `crates/night-core/src/minilab_vm.rs` — `MiniLabVm::reset_session` (`crates/night-ffi/src/lib.rs::night_engine_minilab_reset_session` / `crates/dark-night/src/lnx_bridge.rs::build_minilab_initial_lease_sysex_burst`) |

## 3. 保証の範囲と信頼境界（Trust Boundary）

- **保証するもの**: `MiniLabVm` の有限状態遷移において、Relative エンコーダ入力の急激な絶対値ジャンプ防止、低オクターブ押鍵時のパッド誤爆防止、本体メモリ切替時の LED シャドウ不整合と孤児ノート残存の防止、および `lnx` `Quiesce` 完了時のハードウェア消灯・ノート解放。
- **捨象しているもの（信頼境界外）**: USB / CoreMIDI ドライバ層のパケット欠落、QUIC ネットワーク遅延、SysEx バイト列の 7-bit フレーミング構造（そちらは `formal/lean/MiniLabCore.lean` で構成的に証明）、および Swift / C ABI ポインタ安全性。
