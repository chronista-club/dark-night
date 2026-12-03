-- Pattern 02: Tunnel Chase (112-Panel Depth Arches + Wet Mirror Floor)
-- K1: Brightness | K2: Chase Speed | K3: Cyan/Amber Color Split | K4: Floor Reflection

function tick(inp, rig)
    local res_gain = 0.35 + inp:knob(7) * 1.3
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local bright = inp:blend_knob(1, 3.8 + rms * 2.8, 0.1, 7.5)
    local speed = inp:blend_knob(2, 3.6, 0.3, 9.0)
    local accent = inp:blend_knob(3, 0.45 + peak * 0.45, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.68, 0.10, 0.94)

    rig:set_cell_mode(1.0)
    rig:set_floor_reflection(floor_refl)
    rig:set_backlight(1.4 + peak * 2.5)

    local rows = inp.rows
    local cols = inp.cols
    local phase = (inp.time * speed) % (20.0 * math.pi)

    for r = 1, rows do
        local band = 0.5 + 0.5 * math.sin(phase - r * 0.62)
        local pulse = band ^ 4.0
        local counter = (0.5 + 0.5 * math.sin(-phase * 0.7 + r * 0.85)) ^ 6.0

        for c = 1, cols do
            local edge = (c == 1 or c == cols)
            if edge and counter > 0.25 then
                -- Sparse warm amber / crimson perimeter runners
                local cr = (1.0 * (1.0 - accent * 0.3)) * bright * counter * (0.5 + accent)
                local cg = (0.42 * (1.0 - accent * 0.5)) * bright * counter * (0.5 + accent)
                local cb = (0.12 + accent * 0.45) * bright * counter
                rig:set_cell(r, c, cr, cg, cb, 1.0)
            else
                -- Crisp cool-white & electric-cyan overhead tunnel arches
                local v = (0.015 + pulse * 0.985) * bright
                local r_col = v * (0.86 - accent * 0.45)
                local g_col = v * (0.94 - accent * 0.05)
                local b_col = v * (1.05 + accent * 0.25)
                rig:set_cell(r, c, r_col, g_col, b_col, 1.0)
            end
        end
    end

    -- Pulse Pad 7 (Cue) LED with the tunnel beat
    local beat_led = math.floor(math.clamp(40 + 200 * (0.5 + 0.5 * math.sin(phase)), 0, 255))
    rig:set_pad_led(7, 12, beat_led, 255)
end
