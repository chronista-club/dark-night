// DarkNight Origin Shader — "The Bunker" (5-Color HDR Ceiling Grid + Polished Concrete Reflection)
// Action: mem_1Che9wteBbA793MrGhNT5v
// Compiled via Khronos Slang (`slangc -target metal`)

struct BunkerUniforms
{
    float4 camPosFov;        // xyz: camera pos, w: tan(fov * 0.5)
    float4 camRightAspect;   // xyz: camera right, w: aspect (width / height)
    float4 camUpTime;        // xyz: camera up, w: elapsed_sec
    float4 camForwardFog;    // xyz: camera forward, w: fog_density
    float4 gridDims;         // x: width, y: ceiling_y, z: depth, w: center_z
    float4 gridParams;       // x: rows, y: cols, z: gap, w: seed
    float4 lightControls;    // x: main_hdr_scale, y: accent_hdr_scale, z: active_grid_ratio, w: effective_accent_ratio
    float4 surfaceControls;  // x: floor_reflectivity, y: floor_roughness, z: fog_anisotropy, w: backlight_intensity
    float4 tintAndDimmer;    // xyz: kelvin_tint, w: master_dimmer
    float4 mainColor0;
    float4 mainColor1;
    float4 accentColor0;
    float4 accentColor1;
    float4 accentColor2;
    float4 monolithBounds;   // x: half_w, y: height, z: half_d, w: center_z
    float4 pillarAndSlit;    // x: pillar_x, y: pillar_half_size, z: back_wall_z, w: slit_y
};

struct BunkerRigBuffer
{
    float4 rigMeta;          // xy: monolith XY offset, z: cell_avg_power, w: global_cell_mode_mix
    float4 monolithExtra;    // x: monolith Z offset, y: monolith height scale delta, zw: asymmetric frustum offset (x, y)
    float4 customParams[6];  // 24 custom floats for procedural Slang effects
    float4 gridCells[168];   // xyz: linear RGB HDR emission, w: cell blend weight (0..1)
};

ConstantBuffer<BunkerUniforms> gBunker;
ConstantBuffer<BunkerRigBuffer> gRig;

struct VsOut
{
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

[shader("vertex")]
VsOut vsMain(uint vertexId : SV_VertexID)
{
    float2 uv = float2((vertexId << 1) & 2, vertexId & 2);
    VsOut o;
    o.position = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    return o;
}

uint pcgHash(uint v)
{
    uint state = v * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

float hash01(uint a, uint b, uint seed)
{
    uint h = pcgHash(a * 374761393u + b * 668265263u + seed * 2246822519u);
    return float(h & 0x00ffffffu) / float(0x01000000u);
}

float interleavedGradientNoise(float2 pixelPos)
{
    return frac(52.9829189 * frac(dot(pixelPos, float2(0.06711056, 0.00583715))));
}

float noise2D(float2 p)
{
    float2 i = floor(p);
    float2 f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    uint ix = uint(int(i.x) + 8192);
    uint iy = uint(int(i.y) + 8192);
    float a = hash01(ix, iy, 17u);
    float b = hash01(ix + 1u, iy, 17u);
    float c = hash01(ix, iy + 1u, 17u);
    float d = hash01(ix + 1u, iy + 1u, 17u);
    return lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
}

// Evaluates the 5-color (2 main + 3 sparse accents) HDR ceiling grid at world XZ.
float3 evalCeilingGrid(float2 xz, out float frameMask)
{
    frameMask = 0.0;
    float halfW = gBunker.gridDims.x * 0.5;
    float halfD = gBunker.gridDims.z * 0.5;
    float localX = xz.x + halfW;
    float localZ = (xz.y - gBunker.gridDims.w) + halfD;

    if (localX < 0.0 || localX > gBunker.gridDims.x || localZ < 0.0 || localZ > gBunker.gridDims.z)
    {
        return float3(0.0, 0.0, 0.0);
    }

    float cols = max(gBunker.gridParams.y, 1.0);
    float rows = max(gBunker.gridParams.x, 1.0);
    float2 gridCoord = float2(localX / gBunker.gridDims.x * cols, localZ / gBunker.gridDims.z * rows);
    uint col = min(uint(gridCoord.x), uint(cols) - 1u);
    uint row = min(uint(gridCoord.y), uint(rows) - 1u);
    float2 cellUv = frac(gridCoord);

    // Crisp recessed dark aluminum mullions between light panels
    float gapX = clamp(gBunker.gridParams.z * 0.28, 0.02, 0.16);
    float gapY = clamp(gBunker.gridParams.z * 0.24, 0.02, 0.16);
    float borderX = smoothstep(gapX * 0.72, gapX, cellUv.x) * smoothstep(gapX * 0.72, gapX, 1.0 - cellUv.x);
    float borderY = smoothstep(gapY * 0.72, gapY, cellUv.y) * smoothstep(gapY * 0.72, gapY, 1.0 - cellUv.y);
    float panelMask = borderX * borderY;
    frameMask = panelMask;

    if (panelMask <= 0.001)
    {
        return float3(0.002, 0.0025, 0.0035) * gBunker.tintAndDimmer.w;
    }

    uint seed = uint(max(gBunker.gridParams.w, 0.0));
    float hActive = hash01(col + 11u, row + 29u, seed ^ 0x9e37u);
    float centerWeight = 1.0 - abs((float(col) + 0.5) / cols * 2.0 - 1.0) * 0.35;
    float activeThreshold = gBunker.lightControls.z * (0.75 + 0.25 * centerWeight);

    float2 centered = abs(cellUv - 0.5) * 2.0;
    float diffuserProfile = 1.0 - 0.14 * max(centered.x * centered.x, centered.y * centered.y);

    float3 proceduralLinear;
    if (hActive > activeThreshold)
    {
        proceduralLinear = float3(0.004, 0.005, 0.008) * gBunker.tintAndDimmer.w;
    }
    else
    {
        float hRole = hash01(col, row, seed);
        float hSub = hash01(col + 101u, row + 211u, seed + 7u);
        float hVar = hash01(col + 313u, row + 419u, seed + 19u);

        float accentRatio = gBunker.lightControls.w;
        if (hRole < accentRatio)
        {
            float3 acc = (hSub < 0.38)
                ? gBunker.accentColor0.xyz
                : ((hSub < 0.74) ? gBunker.accentColor1.xyz : gBunker.accentColor2.xyz);
            float pulse = 0.94 + 0.06 * sin(gBunker.camUpTime.w * 1.7 + hVar * 6.28318);
            proceduralLinear = acc * gBunker.lightControls.y * pulse;
        }
        else
        {
            float toneMix = smoothstep(0.20, 0.80, hSub);
            float3 mainBase = lerp(gBunker.mainColor0.xyz, gBunker.mainColor1.xyz, toneMix);
            float variation = 0.90 + 0.20 * hVar;
            proceduralLinear = mainBase * gBunker.lightControls.x * variation;
        }
    }

    float globalCellMode = clamp(gRig.rigMeta.w, 0.0, 1.0);
    float3 panelLinear = proceduralLinear * (1.0 - globalCellMode);
    uint cellIdx = row * uint(cols) + col;
    if (cellIdx < 168u)
    {
        float4 cell = gRig.gridCells[cellIdx];
        float cellMix = clamp(cell.w, 0.0, 1.0);
        panelLinear = lerp(panelLinear, cell.xyz, cellMix);
    }

    // Procedural Slang sub-panel FX driven by Luau `rig:set_custom(1..4, v)` (0.0 = identity)
    float scanMix = clamp(gRig.customParams[0].x, 0.0, 1.0);
    if (scanMix > 0.001)
    {
        float scanFreq = gRig.customParams[0].y > 0.1 ? clamp(gRig.customParams[0].y, 1.0, 32.0) : 8.0;
        float scanPhase = gRig.customParams[0].z;
        float louver = 0.5 + 0.5 * sin((cellUv.y * scanFreq + cellUv.x * 1.5) * 6.2831853 - scanPhase);
        float sharpLouver = smoothstep(0.18, 0.85, louver);
        panelLinear *= lerp(1.0, 0.10 + 1.40 * sharpLouver, scanMix);
    }
    float plasmaMix = clamp(gRig.customParams[0].w, 0.0, 1.0);
    if (plasmaMix > 0.001)
    {
        float phase = gRig.customParams[0].z;
        float2 pUv = cellUv * 3.4 + float2(float(col) * 0.7, float(row) * 0.5);
        float swirl = noise2D(pUv + float2(phase * 0.35, -phase * 0.28)) * 0.65
                    + noise2D(pUv * 2.1 - float2(phase * 0.52, phase * 0.41)) * 0.35;
        float caustic = pow(clamp(swirl * 1.35, 0.0, 1.4), 2.2);
        panelLinear *= lerp(1.0, 0.25 + 1.50 * caustic, plasmaMix);
    }

    // Subtle distance falloff toward far perimeter of the bunker ceiling
    float edgeFade = smoothstep(halfW * 1.06, halfW * 0.86, abs(xz.x));
    return panelLinear * panelMask * diffuserProfile * edgeFade * gBunker.tintAndDimmer.xyz;
}

bool intersectAabb(float3 ro, float3 rd, float3 bMin, float3 bMax, out float tNear, out float3 hitNormal)
{
    float3 safeRd = float3(
        abs(rd.x) < 1e-6 ? 1e-6 : rd.x,
        abs(rd.y) < 1e-6 ? 1e-6 : rd.y,
        abs(rd.z) < 1e-6 ? 1e-6 : rd.z
    );
    float3 invD = 1.0 / safeRd;
    float3 t0 = (bMin - ro) * invD;
    float3 t1 = (bMax - ro) * invD;
    float3 tSmaller = min(t0, t1);
    float3 tBigger = max(t0, t1);
    tNear = max(max(tSmaller.x, tSmaller.y), tSmaller.z);
    float tFar = min(min(tBigger.x, tBigger.y), tBigger.z);
    hitNormal = float3(0.0, 1.0, 0.0);
    if (tNear > tFar || tFar < 0.001)
    {
        return false;
    }
    if (tNear < 0.001)
    {
        tNear = tFar;
    }
    float3 hitP = ro + rd * tNear;
    float3 center = (bMin + bMax) * 0.5;
    float3 halfExt = max((bMax - bMin) * 0.5, float3(1e-4, 1e-4, 1e-4));
    float3 d = (hitP - center) / halfExt;
    float3 ad = abs(d);
    if (ad.x > ad.y && ad.x > ad.z)
        hitNormal = float3(sign(d.x), 0.0, 0.0);
    else if (ad.y > ad.z)
        hitNormal = float3(0.0, sign(d.y), 0.0);
    else
        hitNormal = float3(0.0, 0.0, sign(d.z));
    return true;
}

float3 monolithMinBound()
{
    float cx = gRig.rigMeta.x;
    float by = gRig.rigMeta.y;
    float cz = gBunker.monolithBounds.w + gRig.monolithExtra.x;
    return float3(cx - gBunker.monolithBounds.x, by, cz - gBunker.monolithBounds.z);
}

float3 monolithMaxBound()
{
    float cx = gRig.rigMeta.x;
    float by = gRig.rigMeta.y;
    float cz = gBunker.monolithBounds.w + gRig.monolithExtra.x;
    float h = max(gBunker.monolithBounds.y * max(1.0 + gRig.monolithExtra.y, 0.05), 0.05);
    return float3(cx + gBunker.monolithBounds.x, by + h, cz + gBunker.monolithBounds.z);
}

// Evaluates architectural blockers along a secondary reflection ray for natural dark reflections
float traceReflectionOcclusion(float3 p, float3 dir, float maxT)
{
    float tHit;
    float3 nHit;
    if (intersectAabb(p, dir, monolithMinBound(), monolithMaxBound(), tHit, nHit) && tHit < maxT)
    {
        return 0.06;
    }

    float px = gBunker.pillarAndSlit.x;
    float ps = gBunker.pillarAndSlit.y;
    float ceilY = gBunker.gridDims.y;
    for (int i = 0; i < 5; ++i)
    {
        float pz = 6.0 - float(i) * 5.0;
        if (intersectAabb(p, dir, float3(-px - ps, 0.0, pz - ps), float3(-px + ps, ceilY, pz + ps), tHit, nHit) && tHit < maxT)
            return 0.15;
        if (intersectAabb(p, dir, float3(px - ps, 0.0, pz - ps), float3(px + ps, ceilY, pz + ps), tHit, nHit) && tHit < maxT)
            return 0.15;
    }
    return 1.0;
}

float4 evalBunkerScene(VsOut input, out float outViewDist)
{
    float2 ndc = float2(input.uv.x * 2.0 - 1.0, 1.0 - input.uv.y * 2.0);
    float halfSpanY = gBunker.camPosFov.w;
    float aspect = gBunker.camRightAspect.w;
    float2 viewTan = float2(
        gRig.monolithExtra.z + ndc.x * (aspect * halfSpanY),
        gRig.monolithExtra.w + ndc.y * halfSpanY
    );

    float3 ro = gBunker.camPosFov.xyz;
    float3 rd = normalize(
        gBunker.camForwardFog.xyz
        + gBunker.camRightAspect.xyz * viewTan.x
        + gBunker.camUpTime.xyz * viewTan.y
    );

    float closestT = 1e6;
    int hitKind = 0;
    float3 hitNormal = float3(0.0, 1.0, 0.0);

    float ceilY = gBunker.gridDims.y;
    if (rd.y < -1e-4)
    {
        float tFloor = -ro.y / rd.y;
        if (tFloor > 0.001 && tFloor < closestT)
        {
            closestT = tFloor;
            hitKind = 1;
            hitNormal = float3(0.0, 1.0, 0.0);
        }
    }
    if (rd.y > 1e-4)
    {
        float tCeil = (ceilY - ro.y) / rd.y;
        if (tCeil > 0.001 && tCeil < closestT)
        {
            closestT = tCeil;
            hitKind = 2;
            hitNormal = float3(0.0, -1.0, 0.0);
        }
    }

    float backZ = gBunker.pillarAndSlit.z;
    if (rd.z < -1e-4)
    {
        float tWall = (backZ - ro.z) / rd.z;
        if (tWall > 0.001 && tWall < closestT)
        {
            closestT = tWall;
            hitKind = 5;
            hitNormal = float3(0.0, 0.0, 1.0);
        }
    }
    float rearZ = 18.0;
    if (rd.z > 1e-4)
    {
        float tRear = (rearZ - ro.z) / rd.z;
        if (tRear > 0.001 && tRear < closestT)
        {
            closestT = tRear;
            hitKind = 6;
            hitNormal = float3(0.0, 0.0, -1.0);
        }
    }

    // Side bunker walls at x = +/- 12.5 to enclose the subterranean chamber in deep shadow
    float wallX = 12.5;
    if (abs(rd.x) > 1e-4)
    {
        float targetX = rd.x > 0.0 ? wallX : -wallX;
        float tSide = (targetX - ro.x) / rd.x;
        if (tSide > 0.001 && tSide < closestT)
        {
            closestT = tSide;
            hitKind = 6;
            hitNormal = float3(-sign(rd.x), 0.0, 0.0);
        }
    }

    float tBox;
    float3 nBox;
    if (intersectAabb(ro, rd, monolithMinBound(), monolithMaxBound(), tBox, nBox) && tBox < closestT)
    {
        closestT = tBox;
        hitKind = 3;
        hitNormal = nBox;
    }

    float px = gBunker.pillarAndSlit.x;
    float ps = gBunker.pillarAndSlit.y;
    for (int i = 0; i < 5; ++i)
    {
        float pz = 6.0 - float(i) * 5.0;
        if (intersectAabb(ro, rd, float3(-px - ps, 0.0, pz - ps), float3(-px + ps, ceilY, pz + ps), tBox, nBox) && tBox < closestT)
        {
            closestT = tBox;
            hitKind = 4;
            hitNormal = nBox;
        }
        if (intersectAabb(ro, rd, float3(px - ps, 0.0, pz - ps), float3(px + ps, ceilY, pz + ps), tBox, nBox) && tBox < closestT)
        {
            closestT = tBox;
            hitKind = 4;
            hitNormal = nBox;
        }
    }

    float3 color = float3(0.0008, 0.001, 0.0016) * gBunker.tintAndDimmer.w;
    float3 hitPos = ro + rd * min(closestT, 60.0);

    float procCeilingPower = (gBunker.lightControls.x * (1.0 - gBunker.lightControls.w)
        + gBunker.lightControls.y * gBunker.lightControls.w * 1.4) * gBunker.lightControls.z;
    float avgCeilingPower = procCeilingPower * (1.0 - clamp(gRig.rigMeta.w, 0.0, 1.0)) + gRig.rigMeta.z;
    float3 ambientTint = lerp(gBunker.mainColor0.xyz, gBunker.mainColor1.xyz, 0.45) * gBunker.tintAndDimmer.xyz;

    if (hitKind == 2)
    {
        // Ceiling Grid + Dark Brutalist Coffered Concrete Slab
        float panelMask;
        float3 gridLight = evalCeilingGrid(hitPos.xz, panelMask);
        float slabNoise = 0.85 + 0.3 * noise2D(hitPos.xz * 3.0);
        float3 concreteSlab = float3(0.006, 0.007, 0.009) * slabNoise * avgCeilingPower * 0.09;
        color = gridLight + concreteSlab * (1.0 - panelMask);
        color *= exp(-max(closestT - 18.0, 0.0) * 0.045);
    }
    else if (hitKind == 1)
    {
        // Taut Polished Dark Concrete Floor with Anisotropic Stretched Ceiling Reflection
        float2 tileUv = frac(hitPos.xz / 2.8);
        float seam = smoothstep(0.0, 0.012, tileUv.x) * smoothstep(0.0, 0.012, 1.0 - tileUv.x)
                   * smoothstep(0.0, 0.012, tileUv.y) * smoothstep(0.0, 0.012, 1.0 - tileUv.y);
        float fineGrain = noise2D(hitPos.xz * 28.0) * 0.6 + noise2D(hitPos.xz * 75.0) * 0.4;
        float polishVariation = 0.72 + 0.28 * smoothstep(0.25, 0.80, noise2D(hitPos.xz * 0.45 + float2(2.1, 5.7)));

        // Subtle high-frequency concrete micro-grain + optional Luau acoustic shockwave ripples (`custom 5..6`)
        float micro = (fineGrain - 0.5) * 0.0045 * gBunker.surfaceControls.y;
        float rippleMix = clamp(gRig.customParams[1].x, 0.0, 1.0);
        float2 rippleTilt = float2(0.0, 0.0);
        if (rippleMix > 0.001)
        {
            float2 monoOrigin = float2(gRig.rigMeta.x, gBunker.monolithBounds.w + gRig.monolithExtra.x);
            float2 delta = hitPos.xz - monoOrigin;
            float dist = max(length(delta), 0.05);
            float wave = cos(dist * 3.6 - gRig.customParams[1].y) * exp(-dist * 0.085);
            rippleTilt = (delta / dist) * (wave * 0.026 * rippleMix);
        }
        float3 floorN = normalize(float3(micro + rippleTilt.x, 1.0, micro * 0.7 + rippleTilt.y));

        float3 reflDir = reflect(rd, floorN);
        reflDir.y = max(reflDir.y, 0.025);

        float tToCeil = (ceilY - hitPos.y) / reflDir.y;
        float2 baseCeilXz = hitPos.xz + reflDir.xz * tToCeil;

        // Anisotropic glossy blur: crisp laterally, gently stretched along depth like polished concrete
        float rough = gBunker.surfaceControls.y;
        float2 blurScale = float2(
            rough * 0.55 * clamp(tToCeil * 0.09, 0.08, 1.1),
            rough * 1.15 * clamp(tToCeil * 0.12, 0.14, 2.0)
        );
        float jitter = interleavedGradientNoise(input.position.xy) - 0.5;

        static const float2 kTaps[9] = {
            float2(0.0, 0.0),
            float2(1.0, 0.0), float2(-1.0, 0.0), float2(0.0, 1.0), float2(0.0, -1.0),
            float2(0.7, 0.7), float2(-0.7, 0.7), float2(0.7, -0.7), float2(-0.7, -0.7)
        };

        float3 reflAccum = float3(0.0, 0.0, 0.0);
        float occAccum = 0.0;
        for (int s = 0; s < 9; ++s)
        {
            float2 offset = (kTaps[s] + jitter * 0.28) * blurScale;
            float dummyMask;
            reflAccum += evalCeilingGrid(baseCeilXz + offset, dummyMask);
            float3 sampleDir = normalize(( float3(baseCeilXz.x + offset.x, ceilY, baseCeilXz.y + offset.y) ) - hitPos);
            occAccum += traceReflectionOcclusion(hitPos + float3(0.0, 0.02, 0.0), sampleDir, tToCeil);
        }
        reflAccum /= 9.0;
        float reflOcc = occAccum / 9.0;

        float ndotv = clamp(dot(floorN, -rd), 0.0, 1.0);
        float fresnel = 0.05 + 0.95 * pow(1.0 - ndotv, 4.0);
        float reflWeight = clamp(gBunker.surfaceControls.x * polishVariation * (0.26 + 0.74 * fresnel), 0.0, 0.95);

        // Contact AO around monolith & pillars
        float2 monoCenterXz = float2(gRig.rigMeta.x, gBunker.monolithBounds.w + gRig.monolithExtra.x);
        float monoLiftFade = clamp(gRig.rigMeta.y * 0.6, 0.0, 0.82);
        float2 monoDelta = max(abs(hitPos.xz - monoCenterXz) - gBunker.monolithBounds.xz, float2(0.0, 0.0));
        float monoAo = lerp(smoothstep(0.0, 2.4, length(monoDelta)) * 0.82 + 0.18, 1.0, monoLiftFade);
        float underGrid = smoothstep(gBunker.gridDims.x * 0.72, gBunker.gridDims.x * 0.25, abs(hitPos.x))
                        * smoothstep(gBunker.gridDims.z * 0.72, gBunker.gridDims.z * 0.25, abs(hitPos.z - gBunker.gridDims.w));

        float3 diffuseConcrete = float3(0.007, 0.008, 0.010) * (0.82 + 0.36 * fineGrain) * ambientTint * avgCeilingPower * 0.12 * underGrid * monoAo;

        float slitDist = abs(hitPos.x) * 0.16 + max(hitPos.z - backZ, 0.0) * 0.055;
        float3 slitBounce = float3(0.55, 0.74, 1.0) * gBunker.surfaceControls.w * exp(-slitDist * 0.42) * 0.055 * reflOcc;

        color = (diffuseConcrete + reflAccum * reflWeight * reflOcc * 0.62 + slitBounce) * (0.76 + 0.24 * seam);
        color *= exp(-max(closestT - 15.0, 0.0) * 0.065);
    }
    else if (hitKind == 3 || hitKind == 4)
    {
        // Obsidian Silhouette Monolith (3) & Brutalist Concrete Columns (4)
        float grain = noise2D(hitPos.xy * 10.0 + hitPos.z * 5.0);
        float3 albedo = (hitKind == 3)
            ? float3(0.0025, 0.003, 0.004)
            : float3(0.009, 0.010, 0.013) * (0.82 + 0.36 * grain);

        // Columns catch subtle top-down gradient from the nearest ceiling grid lights
        float verticalGrad = smoothstep(0.0, ceilY, hitPos.y) * 0.75 + 0.25;
        float dummy;
        float3 nearCeil = evalCeilingGrid(hitPos.xz + hitNormal.xz * 1.3, dummy);
        float rim = pow(1.0 - clamp(dot(hitNormal, -rd), 0.0, 1.0), 3.5);
        float backRim = (hitKind == 3) ? (clamp(-hitNormal.z, 0.0, 1.0) * 0.25 + rim * 0.85) : (rim * 0.35);
        float monoRimBoost = (hitKind == 3) ? (1.0 + clamp(gRig.customParams[2].y, 0.0, 4.0)) : 1.0;
        float3 rimGlow = float3(0.60, 0.78, 1.0) * gBunker.surfaceControls.w * backRim * 0.18 * monoRimBoost;

        color = albedo * (ambientTint * avgCeilingPower * 0.22 + nearCeil * 0.32) * verticalGrad + rimGlow;
        color *= exp(-max(closestT - 16.0, 0.0) * 0.06);
    }
    else if (hitKind == 5 || hitKind == 6)
    {
        // Deep Subterranean Concrete Walls + Horizon Slit on Back Wall
        float wallGrain = 0.85 + 0.3 * noise2D(hitPos.xy * 4.0 + hitPos.z * 4.0);
        float3 wallBase = float3(0.003, 0.0035, 0.005) * wallGrain * ambientTint * avgCeilingPower * 0.05;
        if (hitKind == 5)
        {
            float slitY = gBunker.pillarAndSlit.w;
            float dy = abs(hitPos.y - slitY);
            float dx = abs(hitPos.x);
            float slitBoost = 1.0 + clamp(gRig.customParams[2].x, 0.0, 4.0);
            float slitMask = smoothstep(0.11 * (1.0 + 0.35 * (slitBoost - 1.0)), 0.015, dy) * smoothstep(8.5, 6.8, dx);
            float slitHalo = exp(-dy * (3.5 / sqrt(slitBoost))) * smoothstep(10.5, 3.5, dx) * 0.14 * slitBoost;
            float3 slitColor = float3(0.84, 0.92, 1.0) * gBunker.tintAndDimmer.xyz * gBunker.surfaceControls.w * 2.2 * slitBoost;
            color = wallBase + slitColor * (slitMask + slitHalo);
        }
        else
        {
            color = wallBase;
        }
        color *= exp(-max(closestT - 16.0, 0.0) * 0.06);
    }

    // Smooth Jittered Atmospheric Haze + Optional Volumetric Laser Curtain (`custom 7..8`)
    float laserMix = clamp(gRig.customParams[1].z, 0.0, 1.0);
    float fogDensity = max(gBunker.camForwardFog.w, laserMix * 0.05);
    if (fogDensity > 0.0005 && gBunker.tintAndDimmer.w > 0.001)
    {
        float marchMax = min(closestT, 26.0);
        static const int kSteps = 16;
        float dt = marchMax / float(kSteps);
        float jitter = interleavedGradientNoise(input.position.xy);
        float3 fogAccum = float3(0.0, 0.0, 0.0);
        float halfW = gBunker.gridDims.x * 0.52;
        float halfD = gBunker.gridDims.z * 0.52;
        float sweep = gRig.customParams[1].w;
        for (int s = 0; s < kSteps; ++s)
        {
            float t = (float(s) + jitter) * dt;
            float3 sampleP = ro + rd * t;
            if (sampleP.y > 0.0 && sampleP.y < ceilY)
            {
                float inGridFootprint = smoothstep(halfW + 3.0, halfW - 1.5, abs(sampleP.x))
                                      * smoothstep(halfD + 3.0, halfD - 1.5, abs(sampleP.z - gBunker.gridDims.w));
                float heightFalloff = pow(clamp(sampleP.y / ceilY, 0.0, 1.0), 1.6);
                float3 hazeLight = ambientTint * avgCeilingPower * 0.085 * inGridFootprint * (0.25 + 0.75 * heightFalloff);
                if (laserMix > 0.001)
                {
                    float tiltedX = sampleP.x + (ceilY - sampleP.y) * 0.22 * sin(sweep);
                    float beamComb = pow(clamp(0.5 + 0.5 * cos(tiltedX * 2.35 + sweep * 1.4), 0.0, 1.0), 12.0);
                    float depthCurtain = smoothstep(11.5, 2.0, abs(sampleP.z - gBunker.gridDims.w));
                    float3 laserTint = lerp(float3(0.35, 0.74, 1.18), gBunker.accentColor0.xyz, 0.30) * gBunker.tintAndDimmer.xyz;
                    hazeLight += laserTint * beamComb * depthCurtain * (0.35 + 0.65 * heightFalloff) * (1.1 + avgCeilingPower * 0.35) * laserMix * 1.15;
                }
                fogAccum += hazeLight * dt;
            }
        }
        float aniso = 1.0 + max(gBunker.surfaceControls.z, 0.0) * pow(clamp(rd.y * 0.5 + 0.5, 0.0, 1.0), 2.0) * 0.45;
        color = color * exp(-fogDensity * marchMax * 0.35) + fogAccum * fogDensity * aniso * 0.55;
    }

    outViewDist = max(min(closestT, 60.0) * max(dot(rd, gBunker.camForwardFog.xyz), 0.05), 0.05);
    return float4(max(color, float3(0.0, 0.0, 0.0)), 1.0);
}

[shader("fragment")]
float4 fsMain(VsOut input) : SV_Target
{
    float viewDist;
    return evalBunkerScene(input, viewDist);
}

struct StereoPsOut
{
    float4 color : SV_Target;
    float depth : SV_Depth;
};

[shader("fragment")]
StereoPsOut fsMainStereo(VsOut input)
{
    float viewDist;
    StereoPsOut o;
    o.color = evalBunkerScene(input, viewDist);
    o.depth = clamp(gRig.customParams[5].x + gRig.customParams[5].y / viewDist, 0.0, 1.0);
    return o;
}
