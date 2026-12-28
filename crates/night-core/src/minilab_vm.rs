//! Arturia MiniLab mkII の純粋仮想マシン（クッション①: Gear VM — `lnx-gear` 正本 re-export）。
//! Action: `mem_1CiTQercLpu5Vex4Qt4WcC`, `mem_1CiU2EBX8fuNAidHsNn31x`
//! Spec & Design: `docs/spec/13-minilab-gear-vm.md`, `docs/design/13-minilab-gear-vm.md`
//! Canonical Implementation & Formal Proofs (`chronista-club/lnx` PR #84):
//! - Rust: `lnx/crates/lnx-gear/src/minilab.rs`
//! - Lean 4: `lnx/formal/lean/MiniLabCore.lean`
//! - Quint: `lnx/formal/quint/minilab_vm.qnt`

pub use lnx_gear::minilab::{
    GearControlEvent, MiniLabEncoderMode, MiniLabLedColor, MiniLabVm, Rgb8,
    encode_minilab_pad_led_sysex, encode_minilab_param_get_sysex, pad_control_id,
    quantize_rgb_to_minilab,
};
