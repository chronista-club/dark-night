// Action: mem_1CiTQercLpu5Vex4Qt4WcC
// Spec: docs/spec/13-minilab-gear-vm.md (REQ-MLAB-001, REQ-MLAB-002)
// Arturia MiniLab mkII Gear VM (クッション①) のマルチステップ有限状態機械モデル。
// 4つの設計規則（Relative モード尊重・ch10 パッド/ch1 鍵盤分離・メモリリコール時の LED/Note 再同期・Quiesce 全消灯）を
// 1つずつ外した比較モードで、状態遷移列から反例（Invariant violated）が検出されることを検証する。
module minilabVmModel {
  const HONOR_ENCODER_MODE: bool
  const SEPARATE_PAD_CHANNEL: bool
  const RESYNC_ON_MEMORY_RECALL: bool
  const FLUSH_ON_QUIESCE: bool

  type VmState = {
    phase: str,
    // Encoder 1 (0..127 スケール表現、初期値 96 = 0.75 CeilingIntensity)
    encVal: int,
    prevEncVal: int,
    lastStepWasRelTick: bool,
    // 25鍵 (ch 0) と Pad Bank 1 (ch 9, Note 36..43) の分離観測
    lastInputWasKeyboardLowNote: bool,
    padFiredOnLastStep: bool,
    // 発音中ノート集合 (代表ノート {36, 60, 64})
    activeNotes: Set[int],
    // 代表パッド LED (0: Bank1 Camera, 1: Bank2 Pattern) — 0=Off, 1=Lit
    desiredLed0: int,
    desiredLed8: int,
    hwLed0: int,
    hwLed8: int,
    ledShadowClean: bool,
    memoryRecalledSinceSync: bool,
  }

  var state: VmState

  pure def clamp127(v: int): int = {
    if (v < 0) 0 else if (v > 127) 127 else v
  }

  pure def initialState: VmState = {
    phase: "active",
    encVal: 96,
    prevEncVal: 96,
    lastStepWasRelTick: false,
    lastInputWasKeyboardLowNote: false,
    padFiredOnLastStep: false,
    activeNotes: Set(),
    desiredLed0: 1,
    desiredLed8: 1,
    hwLed0: 1,
    hwLed8: 1,
    ledShadowClean: true,
    memoryRecalledSinceSync: false,
  }

  // 1. Relative #1 設定の Encoder 1 (CC 112) から 1〜3 tick (rawCc ∈ {61, 63, 65, 67}) を受信
  pure def applyRelEncoderTick(s: VmState, rawCc: int): VmState = {
    if (s.phase != "active") {
      {
        ...s,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else {
      val nextVal = if (HONOR_ENCODER_MODE) {
        val delta = (rawCc - 64) * 2
        clamp127(s.encVal + delta)
      } else {
        // 誤実装: Relative エンコーダの 61..67 を Absolute 0..127 と誤認して上書き
        clamp127(rawCc)
      }
      {
        ...s,
        prevEncVal: s.encVal,
        encVal: nextVal,
        lastStepWasRelTick: true,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    }
  }

  // 2. Note On 受信: ch=0 (25鍵、Oct-2 時の Note 36 を含む) または ch=9 (Pad 1..8, Note 36)
  pure def applyNoteOn(s: VmState, channel: int, note: int): VmState = {
    if (s.phase != "active") {
      {
        ...s,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else {
      val isPadNoteRange = (note >= 36 and note <= 43)
      val treatAsPad = if (SEPARATE_PAD_CHANNEL) {
        (channel == 9 and isPadNoteRange)
      } else {
        // 誤実装: チャンネルを見ずに Note 36..43 をすべて Pad 1..8 と判定
        isPadNoteRange
      }
      if (treatAsPad) {
        {
          ...s,
          lastStepWasRelTick: false,
          lastInputWasKeyboardLowNote: (channel == 0 and isPadNoteRange),
          padFiredOnLastStep: true,
        }
      } else {
        {
          ...s,
          activeNotes: s.activeNotes.union(Set(note)),
          lastStepWasRelTick: false,
          lastInputWasKeyboardLowNote: (channel == 0 and isPadNoteRange),
          padFiredOnLastStep: false,
        }
      }
    }
  }

  // 3. Note Off (0x80 または 0x90 vel=0) 受信
  pure def applyNoteOff(s: VmState, channel: int, note: int): VmState = {
    if (s.phase != "active") {
      {
        ...s,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else if (channel == 9) {
      {
        ...s,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else {
      {
        ...s,
        activeNotes: s.activeNotes.exclude(Set(note)),
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    }
  }

  // 4. 本体 Shift + Pad 1..8 メモリリコール発生:
  //    ハードウェア内部の LED レジスタが初期値 (0) に巻き戻り、押鍵中ノートのチャンネルも切り替わる
  pure def applyMemoryRecall(s: VmState): VmState = {
    if (s.phase != "active") {
      {
        ...s,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else if (RESYNC_ON_MEMORY_RECALL) {
      // 正実装: activeNotes を全解放し、LED shadow を破棄して Bank 1/2 の両方を即再投影
      {
        ...s,
        activeNotes: Set(),
        hwLed0: s.desiredLed0,
        hwLed8: s.desiredLed8,
        ledShadowClean: true,
        memoryRecalledSinceSync: false,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else {
      // 誤実装: ハードウェア側の LED が消えノートが宙に浮いたのに VM が shadow clean と誤信
      {
        ...s,
        hwLed0: 0,
        hwLed8: 0,
        ledShadowClean: true,
        memoryRecalledSinceSync: true,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    }
  }

  // 5. lnx Quiesce (他アプリへのリース引き渡し / DarkNight 終了)
  pure def applyQuiesce(s: VmState): VmState = {
    if (s.phase == "quiesced") {
      {
        ...s,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else if (FLUSH_ON_QUIESCE) {
      {
        ...s,
        phase: "quiesced",
        activeNotes: Set(),
        hwLed0: 0,
        hwLed8: 0,
        ledShadowClean: false,
        memoryRecalledSinceSync: false,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else {
      // 誤実装: LED 消灯も残存ノート解放もせずに Quiesced を返す
      {
        ...s,
        phase: "quiesced",
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    }
  }

  // 6. リース再取得 (Re-attach)
  pure def applyReattach(s: VmState): VmState = {
    if (s.phase != "quiesced") {
      {
        ...s,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    } else {
      {
        ...s,
        phase: "active",
        activeNotes: Set(),
        hwLed0: s.desiredLed0,
        hwLed8: s.desiredLed8,
        ledShadowClean: true,
        memoryRecalledSinceSync: false,
        lastStepWasRelTick: false,
        lastInputWasKeyboardLowNote: false,
        padFiredOnLastStep: false,
      }
    }
  }

  action init = all {
    state' = initialState
  }

  action step = any {
    {
      nondet rawCc = Set(61, 63, 65, 67).oneOf()
      state' = applyRelEncoderTick(state, rawCc)
    },
    {
      nondet ch = Set(0, 9).oneOf()
      nondet note = Set(36, 60, 64).oneOf()
      state' = applyNoteOn(state, ch, note)
    },
    {
      nondet ch = Set(0, 9).oneOf()
      nondet note = Set(36, 60, 64).oneOf()
      state' = applyNoteOff(state, ch, note)
    },
    state' = applyMemoryRecall(state),
    state' = applyQuiesce(state),
    state' = applyReattach(state),
  }

  // 状態変数のみから導出される 4 つの不変条件（定数フラグへの直接参照ゼロ）
  val relativeEncoderNoAbsoluteJump =
    state.lastStepWasRelTick implies (
      (state.encVal - state.prevEncVal <= 6) and (state.prevEncVal - state.encVal <= 6)
    )

  val keyboardNeverFiresPad =
    state.lastInputWasKeyboardLowNote implies not(state.padFiredOnLastStep)

  val memoryRecallKeepsSync =
    (state.phase == "active" and state.ledShadowClean) implies (
      state.hwLed0 == state.desiredLed0 and
      state.hwLed8 == state.desiredLed8 and
      not(state.memoryRecalledSinceSync)
    )

  val quiesceClearsHardware =
    (state.phase == "quiesced") implies (
      state.hwLed0 == 0 and
      state.hwLed8 == 0 and
      state.activeNotes == Set()
    )

  val allInvariants = and {
    relativeEncoderNoAbsoluteJump,
    keyboardNeverFiresPad,
    memoryRecallKeepsSync,
    quiesceClearsHardware,
    state.encVal >= 0,
    state.encVal <= 127,
  }

  // 6 個の決定的シナリオテスト
  run relEncoderSingleTickTest = init
    .then(all { state' = applyRelEncoderTick(state, 63) })
    .expect(and {
      (state.encVal == 94) == HONOR_ENCODER_MODE,
      relativeEncoderNoAbsoluteJump == HONOR_ENCODER_MODE,
    })

  run lowOctaveKeyboardVsPadTest = init
    .then(all { state' = applyNoteOn(state, 0, 36) })
    .expect(and {
      state.padFiredOnLastStep == not(SEPARATE_PAD_CHANNEL),
      keyboardNeverFiresPad == SEPARATE_PAD_CHANNEL,
    })

  run padChannelTenFiresPadCleanlyTest = init
    .then(all { state' = applyNoteOn(state, 9, 36) })
    .expect(and {
      state.padFiredOnLastStep,
      keyboardNeverFiresPad,
      state.activeNotes == Set(),
    })

  run memoryRecallResyncsBothBanksAndDrainsNotesTest = init
    .then(all { state' = applyNoteOn(state, 0, 60) })
    .then(all { state' = applyMemoryRecall(state) })
    .expect(and {
      (state.hwLed0 == 1 and state.hwLed8 == 1) == RESYNC_ON_MEMORY_RECALL,
      (state.activeNotes == Set()) == RESYNC_ON_MEMORY_RECALL,
      memoryRecallKeepsSync == RESYNC_ON_MEMORY_RECALL,
    })

  run quiesceFlushesLedsAndHeldNotesTest = init
    .then(all { state' = applyNoteOn(state, 0, 64) })
    .then(all { state' = applyQuiesce(state) })
    .expect(and {
      state.phase == "quiesced",
      (state.hwLed0 == 0 and state.hwLed8 == 0 and state.activeNotes == Set()) == FLUSH_ON_QUIESCE,
      quiesceClearsHardware == FLUSH_ON_QUIESCE,
    })

  run reattachRestoresActiveLedsTest = init
    .then(all { state' = applyQuiesce(state) })
    .then(all { state' = applyReattach(state) })
    .expect(and {
      state.phase == "active",
      state.hwLed0 == 1,
      state.hwLed8 == 1,
      memoryRecallKeepsSync,
    })

  // 押鍵中 (C4=60) に Oct -2 域 (C1=36, ch 0) を重ね弾きして個別に解放しても、
  // ch 分離が有効ならパッド誤発火せず全ノートがクリーンに解放される
  run octaveShiftMultiPitchAndReleaseTest = init
    .then(all { state' = applyNoteOn(state, 0, 60) })
    .then(all { state' = applyNoteOn(state, 0, 36) })
    .then(all { state' = applyNoteOff(state, 0, 60) })
    .then(all { state' = applyNoteOff(state, 0, 36) })
    .expect(and {
      state.activeNotes == Set(),
      not(state.padFiredOnLastStep),
    })
}

module naive {
  import minilabVmModel(
    HONOR_ENCODER_MODE=false,
    SEPARATE_PAD_CHANNEL=false,
    RESYNC_ON_MEMORY_RECALL=false,
    FLUSH_ON_QUIESCE=false
  ).*
}

module ignoreRelativeMode {
  import minilabVmModel(
    HONOR_ENCODER_MODE=false,
    SEPARATE_PAD_CHANNEL=true,
    RESYNC_ON_MEMORY_RECALL=true,
    FLUSH_ON_QUIESCE=true
  ).*
}

module mergePadAndKeyChannels {
  import minilabVmModel(
    HONOR_ENCODER_MODE=true,
    SEPARATE_PAD_CHANNEL=false,
    RESYNC_ON_MEMORY_RECALL=true,
    FLUSH_ON_QUIESCE=true
  ).*
}

module skipMemoryRecallResync {
  import minilabVmModel(
    HONOR_ENCODER_MODE=true,
    SEPARATE_PAD_CHANNEL=true,
    RESYNC_ON_MEMORY_RECALL=false,
    FLUSH_ON_QUIESCE=true
  ).*
}

module skipQuiesceFlush {
  import minilabVmModel(
    HONOR_ENCODER_MODE=true,
    SEPARATE_PAD_CHANNEL=true,
    RESYNC_ON_MEMORY_RECALL=true,
    FLUSH_ON_QUIESCE=false
  ).*
}

module minilabCurrent {
  import minilabVmModel(
    HONOR_ENCODER_MODE=true,
    SEPARATE_PAD_CHANNEL=true,
    RESYNC_ON_MEMORY_RECALL=true,
    FLUSH_ON_QUIESCE=true
  ).*
}
