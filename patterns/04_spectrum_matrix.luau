-- Pattern 04: Spectrum Matrix (Architectural Column Meter + Strobe Accents)
-- Drives the 8x14 bunker ceiling as a symmetrical live energy matrix reflected in the floor.

function tick(inp, rig)
    local res_gain = 0.45 + inp:knob(7) * 1.35
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local bright = inp:blend_knob(1, 3.6 + peak * 2.5, 0.1, 7.5)
    local idle_floor = inp:blend_knob(2, 0.28, 0.05, 0.95)
    local accent = inp:blend_knob(3, 0.65, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.78, 0.12, 0.95)

    rig:set_cell_mode(1.0)
    rig:set_floor_reflection(floor_refl)

    local rows = inp.rows
    local cols = inp.cols
    local half_c = (cols + 1) * 0.5

    for c = 1, cols do
        local sym = 1.0 - math.abs(c - half_c) / half_c
        local osc = 0.5 + 0.5 * math.sin(inp.time * (2.2 + sym * 2.5) + c * 0.9)
        local level = math.clamp(idle_floor * (0.4 + 0.6 * osc) + rms * (0.7 + 0.7 * sym) + peak * 0.35, 0.05, 1.0)
        local active_rows = level * rows

        for r = 1, rows do
            -- Lit from the far stage wall (row 1) toward the viewer (row 14)
            local fill = math.clamp(active_rows - (r - 1), 0.0, 1.0)
            local is_tip = math.abs(active_rows - r) < 0.75

            if is_tip then
                -- Peak-hold tip glows vivid crimson/amber
                local tip_e = bright * (0.8 + accent * 0.8)
                rig:set_cell(r, c, tip_e * 1.15, tip_e * (0.35 + (1.0 - accent) * 0.4), tip_e * 0.28, 1.0)
            elseif fill > 0.01 then
                local e = bright * fill * 0.85
                rig:set_cell(r, c, e * 0.82, e * 0.93, e * 1.08, 1.0)
            else
                rig:set_cell(r, c, 0.008, 0.010, 0.015, 1.0)
            end
        end
    end

    rig:set_monolith_scale_y(1.0 + peak * 0.22)
end
