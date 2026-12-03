-- Pattern 07: Rain Caustics (Wet Concrete Acoustic Ripples + Sub-Panel Plasma Canopy)
-- Drives Slang plasma swirl (`custom 4`) and wet concrete floor shockwaves (`custom 5..6`).

function tick(inp, rig)
    local res_gain = 0.45 + inp:knob(7) * 1.3
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local bright = inp:blend_knob(1, 3.5 + rms * 2.4, 0.1, 7.2)
    local drop_rate = inp:blend_knob(2, 2.4, 0.6, 5.5)
    local violet_mix = inp:blend_knob(3, 0.72, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.88, 0.20, 0.96)

    rig:set_cell_mode(1.0)
    rig:set_floor_reflection(floor_refl)
    rig:set_floor_roughness(0.06)
    rig:set_backlight(2.4 + rms * 2.0)

    -- Sub-panel plasma caustics + concentric wet-floor acoustic shockwaves
    local tau = 2.0 * math.pi
    rig:set_custom(3, math.sin(inp.time * 0.38) * 6.0 + math.cos(inp.time * 0.23) * 4.0)
    rig:set_custom(4, 0.82)
    rig:set_custom(5, math.clamp(0.45 + rms * 0.65 + peak * 0.35, 0.0, 1.0))
    rig:set_custom(6, (inp.time * 5.6) % tau)

    local rows = inp.rows
    local cols = inp.cols

    for r = 1, rows do
        for c = 1, cols do
            local seed = (r * 53 + c * 97) % 61
            local phase = (inp.time * drop_rate * (0.7 + (seed % 7) * 0.09) + seed * 0.31) % 1.0
            local droplet = math.exp(-phase * 5.2)
            local swell = 0.22 + 0.18 * math.sin(inp.time * 1.3 + r * 0.4 + c * 0.6)
            local e = bright * (swell + droplet * (0.85 + peak * 0.6))

            local is_violet = (seed % 4 == 0)
            if is_violet then
                rig:set_cell(r, c, e * (0.55 + 0.35 * violet_mix), e * 0.38, e * (0.95 + 0.35 * violet_mix), 1.0)
            else
                rig:set_cell(r, c, e * 0.68, e * 0.88, e * 1.15, 1.0)
            end
        end
    end

    rig:set_monolith_offset(0.0, 0.08 + rms * 0.22, 0.0)
end
