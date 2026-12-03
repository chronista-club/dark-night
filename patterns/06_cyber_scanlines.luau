-- Pattern 06: Cyber Scanlines (Slang Sub-Panel Louver Shutter + Opposing Diagonal Crossfire)
-- Combines 112-panel diagonal vectors with high-frequency Slang fragment scanlines (`custom 1..3`).

function tick(inp, rig)
    local res_gain = 0.45 + inp:knob(7) * 1.25
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local bright = inp:blend_knob(1, 3.8 + rms * 2.2, 0.1, 7.5)
    local louver_freq = inp:blend_knob(2, 10.0, 3.0, 20.0)
    local cross_mix = inp:blend_knob(3, 0.68, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.84, 0.15, 0.95)

    rig:set_cell_mode(1.0)
    rig:set_floor_reflection(floor_refl)
    rig:set_backlight(2.2 + peak * 2.0)

    -- Drive Slang sub-panel louver scanlines inside every ceiling luminaire & floor reflection
    local tau = 2.0 * math.pi
    rig:set_custom(1, math.clamp(0.72 + rms * 0.28, 0.0, 1.0))
    rig:set_custom(2, louver_freq)
    rig:set_custom(3, (inp.time * 5.8) % tau)

    local rows = inp.rows
    local cols = inp.cols
    local speed = 3.6

    for r = 1, rows do
        for c = 1, cols do
            local d1 = math.sin((r * 0.55 + c * 0.85) - inp.time * speed)
            local d2 = math.sin((r * 0.55 - c * 0.85) - inp.time * (speed * 0.82))
            local beam_ice = math.max(0.0, d1) ^ 4
            local beam_amber = (math.max(0.0, d2) ^ 5) * cross_mix

            local red = bright * (0.03 + beam_ice * 0.65 + beam_amber * 1.25)
            local grn = bright * (0.04 + beam_ice * 0.92 + beam_amber * 0.55)
            local blu = bright * (0.06 + beam_ice * 1.25 + beam_amber * 0.18)
            rig:set_cell(r, c, red, grn, blu, 1.0)
        end
    end
end
