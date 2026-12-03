-- Pattern 08: Laser Cathedral (Volumetric Light Curtain + Blazing Horizon Slit + Full Matrix)
-- Climax architecture: drives Slang volumetric light curtains (`custom 7..8`) and slit/rim (`custom 9..10`).

function tick(inp, rig)
    local res_gain = 0.5 + inp:knob(7) * 1.4
    local rms = inp.energy_rms * res_gain
    local peak = inp.energy_peak * res_gain

    local bright = inp:blend_knob(1, 4.4 + peak * 2.8, 0.2, 8.5)
    local curtain_mix = inp:blend_knob(2, 0.90, 0.0, 1.0)
    local crimson_mix = inp:blend_knob(3, 0.78, 0.0, 1.0)
    local floor_refl = inp:blend_knob(4, 0.86, 0.20, 0.96)

    rig:set_cell_mode(1.0)
    rig:set_floor_reflection(floor_refl)
    rig:set_fog(0.055 + rms * 0.035)
    rig:set_backlight(4.2 + peak * 3.0)

    -- Volumetric sweeping light curtains + blazing horizon slit + obsidian monolith rim
    local tau = 2.0 * math.pi
    rig:set_custom(1, 0.42)
    rig:set_custom(2, 6.0)
    rig:set_custom(3, (inp.time * 6.0) % tau)
    rig:set_custom(7, curtain_mix)
    rig:set_custom(8, (inp.time * 1.35) % (10.0 * math.pi))
    rig:set_custom(9, 1.4 + peak * 1.6)
    rig:set_custom(10, 1.6 + rms * 1.8)

    local rows = inp.rows
    local cols = inp.cols
    local center_c = (cols + 1) * 0.5

    for r = 1, rows do
        local z_wave = 0.5 + 0.5 * math.cos(r * 0.65 - inp.time * 5.2)
        for c = 1, cols do
            local dist_c = math.abs(c - center_c)
            local cathedral_arch = math.max(0.0, 1.0 - math.abs(dist_c - (1.2 + 1.8 * z_wave)) * 0.65)
            local pulse = (cathedral_arch ^ 2) * (0.75 + peak * 0.65)
            local spine = (dist_c < 1.1) and (0.45 + 0.55 * z_wave) or 0.0

            local e_ice = bright * (0.08 + pulse * 0.95)
            local e_crim = bright * spine * crimson_mix * 1.15
            rig:set_cell(
                r,
                c,
                e_ice * 0.78 + e_crim * 1.25,
                e_ice * 0.92 + e_crim * 0.24,
                e_ice * 1.16 + e_crim * 0.32,
                1.0
            )
        end
    end

    rig:set_monolith_offset(0.0, 0.14 + peak * 0.28, 0.0)
    rig:set_monolith_scale_y(1.05 + rms * 0.22)
end
