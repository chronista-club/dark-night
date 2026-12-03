-- Pattern 05: Ember Awakening (Subterranean Pitch-Darkness -> Igniting Ceiling Stars)
-- Crafted for slow dramatic openings: as K1 rises from 0 -> 1, isolated panels ignite one by one
-- while a razor-thin horizon slit and obsidian monolith rim glimmer in the dark.

function tick(inp, rig)
    local res_gain = 0.4 + inp:knob(7) * 1.1
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local auto_wake = 0.38 + 0.28 * math.sin(inp.time * 0.45) + rms * 0.35
    local wake = inp:blend_knob(1, auto_wake, 0.0, 1.0)
    local spread = inp:blend_knob(2, 0.55, 0.10, 1.0)
    local warmth = inp:blend_knob(3, 0.62, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.76, 0.15, 0.94)

    rig:set_cell_mode(1.0)
    rig:set_floor_reflection(floor_refl)
    rig:set_backlight(0.9 + wake * 3.8 + peak * 1.4)
    rig:set_fog(0.018 + wake * 0.030)

    -- Subtle horizon slit & monolith rim glow so silhouette stands out even in near-pitch darkness
    rig:set_custom(9, (1.0 - wake * 0.45) * 1.8)
    rig:set_custom(10, 0.8 + wake * 1.4)

    local rows = inp.rows
    local cols = inp.cols
    local center_c = (cols + 1) * 0.5

    for r = 1, rows do
        for c = 1, cols do
            -- Deterministic pseudo-hash in [0, 1) ordering which panels awaken first
            local h = ((r * 37 + c * 91) % 97) / 97.0
            local center_bias = 1.0 - (math.abs(c - center_c) / center_c) * 0.42
            local threshold = wake * spread * (0.65 + 0.55 * center_bias)

            if h < threshold then
                local life = math.clamp((threshold - h) * 3.2, 0.0, 1.0)
                local flicker = 0.72 + 0.28 * math.sin(inp.time * (1.4 + h * 2.6) + h * 12.0)
                local e = (0.35 + wake * 5.2 + peak * 1.6) * (life ^ 1.5) * flicker
                local is_ember = ((r * 13 + c * 29) % 7) == 0
                if is_ember then
                    rig:set_cell(r, c, e * (0.95 + warmth * 0.4), e * 0.44, e * 0.20, 1.0)
                else
                    rig:set_cell(r, c, e * 0.78, e * 0.91, e * 1.12, 1.0)
                end
            else
                rig:set_cell(r, c, 0.0, 0.0, 0.0, 1.0)
            end
        end
    end
end
