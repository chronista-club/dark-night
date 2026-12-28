# Lean 4 構造モデル (`formal/lean/`)

Arturia MiniLab mkII Gear VM（クッション①: `night_core::minilab_vm`）の純粋計算核について、任意の入力に対する構造法則と誤実装の反例定理を **空公理（`does not depend on any axioms`）** で構成的に証明します。

## 1. 実行コマンドと合格条件

```sh
bun formal/lean/check.ts
# または直接:
lean -DwarningAsError=true formal/lean/MiniLabCore.lean
```

- ツールチェーン: `leanprover/lean4:v4.36.0`（`formal/lean/lean-toolchain` 固定、外部 Lake パッケージ依存ゼロ）。
- 合格条件:
  1. コメント除去後ソースに対する静的プリフライトで `sorry` / `admit` / `axiom` / `native_decide` / `@[implemented_by]` / `@[extern]` / `@[csimp]` / `run_cmd` / `by_elab` / `elab` / `macro` / `initialize` / `builtin_initialize` / `unsafe` がゼロであること。
  2. 全 17 定理すべてに `#print axioms` が付与され、Lean カーネルが全定理について **`does not depend on any axioms`**（`Classical.choice` / `propext` / `Quot.sound` / `Lean.ofReduceBool` すら含まない完全空集合）を報告すること。

## 2. 実装との対応表

| Lean 4 定義 / 定理 | 検証内容 | 実コードの対応箇所 |
|---|---|---|
| `MiniLabLedColor.toByte`, `colorByte_lt_128`, `colorByte_injective` | 離散 8 色コード `{00,01,04,05,10,11,14,7F}` の 7-bit 境界と単射性 | `crates/night-core/src/minilab_vm.rs` — `MiniLabLedColor::to_sysex_byte` |
| `padControlId`, `padControlId_in_7bit_range`, `padControlId_injective` | Bank 1/2 の 16 パッド ID (`0x70..0x7F`) の境界と単射性 | `crates/night-core/src/minilab_vm.rs` — `pad_control_id` |
| `encodePadLedSysex`, `encodePadLedSysex_valid_midi_sysex`, `encodePadLedSysex_injective` | 12-byte Arturia Pad LED SysEx の `F0..F7` 構造・全データバイト `< 128` 保証・単射性 | `crates/night-core/src/minilab_vm.rs` — `encode_minilab_pad_led_sysex` |
| `naiveRawBytePadSysex_violates_7bit` (**反例定理**) | 8-bit 輝度値を未量子化で埋め込むと `0xFF` で MIDI 1.0 SysEx が壊れることの証明 | 量子化必須の根拠 |
| `quantizeRgbToMiniLab`, `quantize_dark_below_floor_is_off`, `quantize_surjective` | 論理 `Rgb8` → MiniLab 8 色整数写像の暗転閾値 (`< 24`) と全 8 色への全射性 | `crates/night-core/src/minilab_vm.rs` — `quantize_rgb_to_minilab` |
| `decodeRelative1`, `applyRelativeStep_bounded`, `naiveAbsoluteMisread_causes_large_jump` (**反例定理**) | Relative #1 (`64` 基準) 復号・クランプ境界 `[0, maxVal]`・Absolute 誤認時の値飛び反例 | `crates/night-core/src/minilab_vm.rs` — `MiniLabEncoderMode::decode_relative_ticks` |

## 3. 保証の範囲と信頼境界（Trust Boundary）

- **保証するもの**: SysEx エンコーダ・8色量子化・Relative エンコーダ復号の純粋算術アルゴリズムに関する上記の構造性質。
- **捨象しているもの（信頼境界外）**: マルチステップの状態遷移と `lnx` `Quiesce` ライフサイクル（そちらは `formal/quint/minilab_vm.qnt` で検査）、Rust 浮動小数点 `f64` 丸め誤差、および OS / CoreMIDI / FFI 境界。なお `formal/lean/check.ts` の静的プリフライトは主要な elaborator / コンパイラ抜け道に対する実務防御であり、独立カーネルリプレイ検証器そのものではありません。
