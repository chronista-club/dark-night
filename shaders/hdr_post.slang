// DarkNight HDR Post-Process Pass — Soft Architectural Bloom + EDR / ACES Tone Mapping
// Action: mem_1Che9wteBbA793MrGhNT5v

struct PostUniforms
{
    float4 texelAndMode; // xy: 1.0 / resolution, z: bloom_intensity, w: output_mode (0.0 = sRGB SDR, 1.0 = Linear EDR HDR)
};

ConstantBuffer<PostUniforms> gPost;
Texture2D<float4> gHdrScene;
SamplerState gLinearSampler;

struct VsOut
{
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

[shader("vertex")]
VsOut vsPost(uint vertexId : SV_VertexID)
{
    float2 uv = float2((vertexId << 1) & 2, vertexId & 2);
    VsOut o;
    o.position = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    return o;
}

float3 extractBright(float3 c)
{
    float lum = dot(c, float3(0.2126, 0.7152, 0.0722));
    float knee = smoothstep(0.65, 1.85, lum);
    return c * knee;
}

float3 acesFilm(float3 x)
{
    float a = 2.51;
    float b = 0.03;
    float c = 2.43;
    float d = 0.59;
    float e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

float3 linearToSrgb(float3 c)
{
    float3 clamped = clamp(c, 0.0, 1.0);
    float3 lo = clamped * 12.92;
    float3 hi = 1.055 * pow(clamped, 1.0 / 2.4) - 0.055;
    return float3(
        clamped.x <= 0.0031308 ? lo.x : hi.x,
        clamped.y <= 0.0031308 ? lo.y : hi.y,
        clamped.z <= 0.0031308 ? lo.z : hi.z
    );
}

[shader("fragment")]
float4 fsPost(VsOut input) : SV_Target
{
    float2 uv = input.uv;
    float2 texel = gPost.texelAndMode.xy;
    float3 baseHdr = gHdrScene.Sample(gLinearSampler, uv).rgb;

    // Two-ring architectural bloom halo around high-nit ceiling panels and slit
    static const float2 kRing[8] = {
        float2(1.0, 0.0), float2(-1.0, 0.0), float2(0.0, 1.0), float2(0.0, -1.0),
        float2(0.707, 0.707), float2(-0.707, 0.707), float2(0.707, -0.707), float2(-0.707, -0.707)
    };

    float3 bloom = float3(0.0, 0.0, 0.0);
    for (int i = 0; i < 8; ++i)
    {
        bloom += extractBright(gHdrScene.Sample(gLinearSampler, uv + kRing[i] * texel * 3.5).rgb) * 0.65;
        bloom += extractBright(gHdrScene.Sample(gLinearSampler, uv + kRing[i] * texel * 10.5).rgb) * 0.35;
    }
    bloom /= 8.0;

    float3 combined = baseHdr + bloom * gPost.texelAndMode.z;

    // Subtle vignette to anchor the bunker corners in darkness
    float2 centered = uv * 2.0 - 1.0;
    float vignette = 1.0 - 0.18 * dot(centered, centered);
    combined *= clamp(vignette, 0.65, 1.0);

    if (gPost.texelAndMode.w > 0.5)
    {
        // Linear Extended Dynamic Range (EDR) output: preserve > 1.0 highlights for XDR displays
        float3 softShoulder = combined / (1.0 + combined * 0.22);
        return float4(max(softShoulder, float3(0.0, 0.0, 0.0)), 1.0);
    }
    else
    {
        float3 mapped = acesFilm(combined * 0.92);
        return float4(linearToSrgb(mapped), 1.0);
    }
}
