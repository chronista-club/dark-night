-- Pattern 03: Radial Ripple (Concentric Shockwaves + Levitating Monolith)
-- K1: Ring Brightness | K2: Ring Density | K3: Amber/Cyan Balance | P7 / [C]: Cue Burst

function tick(inp, rig)
    local res_gain = 0.4 + inp:knob(7) * 1.3
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local bright = inp:blend_knob(1, 4.0 + peak * 3.0, 0.1, 8.0)
    local freq = inp:blend_knob(2, 1.15, 0.4, 2.6)
    local accent = inp:blend_knob(3, 0.55, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.72, 0.10, 0.95)

    rig:set_cell_mode(1.0)
    rig:set_floor_reflection(floor_refl)

    local cue_flare = 0.0
    if inp.cue_age >= 0.0 and inp.cue_age < 2.0 then
        cue_flare = math.exp(-inp.cue_age * 2.2)
    end

    local cx = (inp.cols + 1) * 0.5
    local cy = (inp.rows + 1) * 0.5

    for r = 1, inp.rows do
        for c = 1, inp.cols do
            local dx = (c - cx) * 1.15
            local dy = (r - cy) * 0.75
            local dist = math.sqrt(dx * dx + dy * dy)

            local ring = (0.5 + 0.5 * math.sin(dist * freq * 1.8 - inp.time * 3.4)) ^ 5.0
            local shock = 0.0
            if cue_flare > 0.01 then
                local shock_front = inp.cue_age * 9.0
                shock = math.exp(-((dist - shock_front) ^ 2) * 1.5) * cue_flare * 1.8
            end

            local e = (0.012 + ring * 0.85 + shock) * bright
            -- Blend between crisp ice-cyan inner rings and warm amber shockwaves
            local warm = math.clamp(shock + accent * 0.45, 0.0, 1.0)
            local cr = e * (0.25 + 0.95 * warm)
            local cg = e * (0.85 - 0.22 * warm)
            local cb = e * (1.10 - 0.82 * warm)
            rig:set_cell(r, c, cr, cg, cb, 1.0)
        end
    end

    -- Levitate the obsidian monolith gently with the ripple & cue burst
    local hover = 0.12 + 0.10 * math.sin(inp.time * 1.5) + rms * 0.30 + cue_flare * 0.45
    rig:set_monolith_offset(0.0, hover, 0.0)
    rig:set_backlight(1.2 + cue_flare * 3.5 + peak * 1.5)
end
