-- Pattern 01: Bunker Breathe (Origin 5-Color Grid + Gentle Depth Wave)
-- Edit and save while DarkNight is running to hot-reload instantly!

function tick(inp, rig)
    local res_gain = 0.4 + inp:knob(7) * 1.2
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local auto_main = 2.8 + 0.55 * math.sin(inp.time * 0.9) + rms * 2.4
    local main_hdr = inp:blend_knob(1, auto_main, 0.0, 6.5)
    local density = inp:blend_knob(2, 0.92, 0.05, 1.0)
    local accent_mix = inp:blend_knob(3, 0.68 + peak * 0.25, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.44 + rms * 0.25, 0.08, 0.92)

    rig:set_main_light(main_hdr)
    rig:set_grid_density(density)
    rig:set_accent_light(accent_mix * 5.2 + peak * 1.8)
    rig:set_floor_reflection(floor_refl)

    -- Overlay a subtle breathing light wave along the 14 rows without hiding the 5-color palette
    rig:set_cell_mode(0.0)
    local rows = inp.rows
    local cols = inp.cols
    for r = 1, rows do
        local z_norm = (r - 1) / math.max(rows - 1, 1)
        local wave = math.max(0.0, math.sin(inp.time * 1.6 - z_norm * 4.2))
        local glow = (wave ^ 3) * (0.35 + peak * 0.55)
        if glow > 0.03 then
            for c = 1, cols do
                rig:set_cell(r, c, 0.88 * main_hdr, 0.94 * main_hdr, 1.05 * main_hdr, math.min(glow, 0.65))
            end
        end
    end

    -- Subtle monolith levitation on heavy audio peaks
    rig:set_monolith_offset(0.0, rms * 0.18, 0.0)
end
