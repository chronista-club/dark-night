// Action: mem_1CheEjktMSxYknKkXdCde6
// Spec: docs/spec/03-lnx-lpd8-bridge.md (REQ-M2A-001, REQ-M2A-002)

use night_core::{
    ControlSurfaceState, Lpd8InputEvent, Lpd8Knob, Lpd8MidiMapper, Lpd8Pad, Rgb8, TimeUs,
    derive_logical_pad_colors, encode_lpd8_led_sysex, encode_lpd8_program_get,
};

#[test]
fn req_m2a_001_decodes_knobs_and_pads_across_programs_and_note_or_cc_modes() {
    let mut mapper = Lpd8MidiMapper::new();

    // 1. Program 1 K1 (CC 79 = 127 -> 1.0) & Program 2 K3 (CC 89 = 64 -> ~0.5039)
    let ev_k1 = mapper.decode_packet(&[0xB0, 79, 127]);
    assert_eq!(
        ev_k1,
        vec![Lpd8InputEvent::Knob {
            knob: Lpd8Knob::CeilingIntensity,
            normalized: 1.0,
        }]
    );
    let ev_k3 = mapper.decode_packet(&[0xB0, 89, 0]);
    assert_eq!(
        ev_k3,
        vec![Lpd8InputEvent::Knob {
            knob: Lpd8Knob::AccentMix,
            normalized: 0.0,
        }]
    );

    // 2. Pad Note mode: top row 44..=47 -> Camera1..=4, bottom row 40..=43 -> Blackout..=ReleaseOverrides
    // NoteOn with velocity 0 must be treated as NoteOff (ignored)
    let ev_notes = mapper.decode_packet(&[0x99, 44, 100, 0x99, 44, 0, 0x89, 44, 64, 0x99, 40, 90]);
    assert_eq!(
        ev_notes,
        vec![
            Lpd8InputEvent::Pad(Lpd8Pad::Camera1),
            Lpd8InputEvent::Pad(Lpd8Pad::Blackout),
        ]
    );

    // 3. Pad CC mode (Prog 1 CC 12..=19): triggers ONLY on rising edge >= 64, never on release (0)
    assert_eq!(
        mapper.decode_packet(&[0xB0, 16, 127]),
        vec![Lpd8InputEvent::Pad(Lpd8Pad::Blackout)]
    );
    assert!(
        mapper.decode_packet(&[0xB0, 16, 127]).is_empty(),
        "holding CC at 127 must not re-fire toggle"
    );
    assert!(
        mapper.decode_packet(&[0xB0, 16, 0]).is_empty(),
        "releasing pad CC to 0 must not re-fire toggle"
    );
    assert_eq!(
        mapper.decode_packet(&[0xB0, 16, 127]),
        vec![Lpd8InputEvent::Pad(Lpd8Pad::Blackout)],
        "pressing again after release fires cleanly"
    );
}

#[test]
fn req_m2a_001_learns_custom_knob_and_pad_assignments_from_program_get_sysex() {
    let req = encode_lpd8_program_get(1).expect("program 1 get request");
    assert_eq!(req, [0xF0, 0x47, 0x7F, 0x4C, 0x03, 0x00, 0x01, 0x01, 0xF7]);
    assert!(encode_lpd8_program_get(0).is_none());

    // Build a 173-byte LPD8 mk2 Program reply frame matching real hardware firmware (0x01, 0x29 header, 165B payload):
    // payload[0..5] = header (prog=1), payload[5..133] = 8 pads * 16B (top-first entry 0..7), payload[133..165] = 8 knobs * 4B
    let mut payload = vec![0u8; 165];
    payload[0] = 1;
    // Entry 0 (= logical pad 0 = Camera1) given custom note 72, custom pad CC 28
    payload[5] = 72;
    payload[6] = 28;
    // Knob 0 (CeilingIntensity) given custom CC 3
    payload[133] = 3;

    let mut sysex = vec![0xF0, 0x47, 0x7F, 0x4C, 0x03, 0x01, 0x29];
    sysex.extend_from_slice(&payload);
    sysex.push(0xF7);

    let mut mapper = Lpd8MidiMapper::new();
    assert!(mapper.decode_packet(&sysex).is_empty());

    assert_eq!(
        mapper.decode_packet(&[0x90, 72, 110]),
        vec![Lpd8InputEvent::Pad(Lpd8Pad::Camera1)]
    );
    assert_eq!(
        mapper.decode_packet(&[0xB0, 3, 127]),
        vec![Lpd8InputEvent::Knob {
            knob: Lpd8Knob::CeilingIntensity,
            normalized: 1.0,
        }]
    );

    // Real CoreMIDI USB-MIDI 1.0 splits 173B SysEx across multiple MIDIPackets (with optional 0xF8 realtime interleaved).
    let mut frag_mapper = Lpd8MidiMapper::new();
    assert!(frag_mapper.decode_packet(&sysex[0..48]).is_empty());
    assert!(frag_mapper.decode_packet(&[0xF8]).is_empty());
    assert!(frag_mapper.decode_packet(&sysex[48..120]).is_empty());
    assert!(frag_mapper.decode_packet(&sysex[120..]).is_empty());
    assert_eq!(
        frag_mapper.decode_packet(&[0x90, 72, 100, 0xB0, 3, 127]),
        vec![
            Lpd8InputEvent::Pad(Lpd8Pad::Camera1),
            Lpd8InputEvent::Knob {
                knob: Lpd8Knob::CeilingIntensity,
                normalized: 1.0,
            },
        ]
    );
}

#[test]
fn req_m2a_002_encodes_56_byte_rgb_led_sysex_with_swapped_hardware_pad_rows() {
    let mut surface = ControlSurfaceState::new();
    surface.hit_pad(Lpd8Pad::Camera2, TimeUs(100));
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.5); // marks override -> P8 Release lit
    let logical = derive_logical_pad_colors(&surface);

    // Selected Camera2 (logical index 1) is brighter than unselected Camera1 (logical index 0)
    let lum = |c: Rgb8| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
    assert!(lum(logical[1]) > lum(logical[0]));
    assert!(
        lum(logical[7]) > 0,
        "ReleaseOverrides pad glows when knob overridden"
    );

    // Verify exact 56-byte layout and bottom-row-first swap
    let mut distinct = [Rgb8::OFF; 8];
    distinct[0] = Rgb8::new(255, 0, 0); // logical 0 (top-left) -> must land at hardware cell 4!
    distinct[4] = Rgb8::new(0, 255, 128); // logical 4 (bottom-left) -> must land at hardware cell 0!

    let frame = encode_lpd8_led_sysex(&distinct);
    assert_eq!(&frame[0..7], &[0xF0, 0x47, 0x7F, 0x4C, 0x06, 0x00, 0x30]);
    assert_eq!(frame[55], 0xF7);

    // Hardware cell 0 starts at byte 7 (6 bytes: R_hi, R_lo, G_hi, G_lo, B_hi, B_lo) -> logical[4] (0, 255, 128)
    assert_eq!(&frame[7..13], &[0x00, 0x00, 0x01, 0x7F, 0x01, 0x00]);
    // Hardware cell 4 starts at byte 7 + 4*6 = 31 -> logical[0] (255, 0, 0)
    assert_eq!(&frame[31..37], &[0x01, 0x7F, 0x00, 0x00, 0x00, 0x00]);
}
