#ifndef NIGHT_FFI_H
#define NIGHT_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct NightVisionEngine NightVisionEngine;

typedef struct NightEyeViewC {
    float position[3];
    float right[3];
    float up[3];
    float forward[3];
    float tangents[4];
    float depth_proj[2];
} NightEyeViewC;

typedef struct NightMiniLabTelemetryC {
    float pitch_bend;
    float mod_wheel;
    uint8_t last_pad_bank;
    int8_t last_active_pad;
    uint16_t bank_event_seq;
    uint8_t active_notes_bitmap[16];
} NightMiniLabTelemetryC;

NightVisionEngine *night_engine_new(bool autoplay);
NightVisionEngine *night_engine_new_standby(void);
void night_engine_free(NightVisionEngine *engine);

int32_t night_engine_pattern_count(const NightVisionEngine *engine);
int32_t night_engine_active_pattern_index(const NightVisionEngine *engine);
void night_engine_select_pattern(NightVisionEngine *engine, int32_t pattern_index);

void night_engine_set_story_playing(NightVisionEngine *engine, bool playing, double now_sec);
bool night_engine_is_story_playing(const NightVisionEngine *engine);
float night_engine_story_position_sec(const NightVisionEngine *engine, double now_sec);
float night_engine_story_duration_sec(const NightVisionEngine *engine);
void night_engine_rewind_story(NightVisionEngine *engine, double now_sec);

void night_engine_set_exposure_scale(NightVisionEngine *engine, float scale);
bool night_engine_is_demo_enabled(const NightVisionEngine *engine);
void night_engine_set_demo_enabled(NightVisionEngine *engine, bool enabled);
void night_engine_set_knob(NightVisionEngine *engine, int32_t knob_index_1based, float normalized);
float night_engine_effective_knob(const NightVisionEngine *engine, int32_t knob_index_1based);
void night_engine_trigger_flash(NightVisionEngine *engine, double now_sec);
void night_engine_release_overrides(NightVisionEngine *engine, double now_sec);

bool night_engine_set_dnvp_secret(
    NightVisionEngine *engine,
    const uint8_t *secret_bytes,
    size_t secret_len
);
bool night_engine_ingest_dnvp(
    NightVisionEngine *engine,
    const uint8_t *bytes,
    size_t len,
    double now_sec
);
bool night_engine_is_remote_live(const NightVisionEngine *engine, double now_sec);

void night_engine_advance_frame(NightVisionEngine *engine, double now_sec);
bool night_engine_fill_eye_buffers(
    const NightVisionEngine *engine,
    const NightEyeViewC *eye,
    uint8_t *out_uniforms_256,
    uint8_t *out_rig_2816
);

int32_t night_engine_camera_count(const NightVisionEngine *engine);
int32_t night_engine_active_camera_index(const NightVisionEngine *engine);
void night_engine_set_active_camera(NightVisionEngine *engine, int32_t camera_index);
bool night_engine_is_blackout(const NightVisionEngine *engine);
void night_engine_set_blackout(NightVisionEngine *engine, bool blackout);
bool night_engine_is_knob_overridden(const NightVisionEngine *engine, int32_t knob_index_1based);
bool night_engine_has_lighting_override(const NightVisionEngine *engine);

void night_engine_set_field_resonance(
    NightVisionEngine *engine,
    bool active,
    double rms,
    double peak,
    double bpm,
    bool has_bpm,
    bool playing,
    double story_beat,
    bool has_story_beat,
    double now_sec
);
void night_engine_trigger_field_cue(
    NightVisionEngine *engine,
    const uint8_t *kind_utf8,
    size_t kind_len,
    double now_sec
);
bool night_engine_apply_vision_light(
    NightVisionEngine *engine,
    double ceiling,
    bool has_ceiling,
    double floor,
    bool has_floor,
    double density,
    bool has_density,
    double accent_mix,
    bool has_accent_mix,
    bool blackout,
    bool released,
    double now_sec
);
bool night_engine_fill_camera_buffers(
    const NightVisionEngine *engine,
    float aspect,
    uint8_t *out_uniforms_256,
    uint8_t *out_rig_2816
);
bool night_engine_fill_pad_leds(const NightVisionEngine *engine, uint8_t *out_rgb_24);
size_t night_engine_encode_dnvp(
    const NightVisionEngine *engine,
    uint64_t seq,
    uint8_t flash_seq,
    uint8_t *out_dnvp,
    size_t out_cap
);

void night_engine_minilab_reset_session(NightVisionEngine *engine);
size_t night_engine_minilab_write_probe_burst(
    const NightVisionEngine *engine,
    uint8_t *out_bytes,
    size_t out_cap
);
size_t night_engine_minilab_pull_led_sysex(
    NightVisionEngine *engine,
    uint8_t *out_bytes,
    size_t out_cap
);
size_t night_engine_minilab_quiesce(
    NightVisionEngine *engine,
    uint8_t *out_bytes,
    size_t out_cap
);
void night_engine_minilab_set_virtual_key(
    NightVisionEngine *engine,
    uint8_t note,
    uint8_t velocity,
    bool pressed,
    double now_sec
);
void night_engine_minilab_set_virtual_pitch(
    NightVisionEngine *engine,
    float bipolar,
    double now_sec
);
void night_engine_minilab_set_virtual_mod(
    NightVisionEngine *engine,
    float normalized,
    double now_sec
);
bool night_engine_lpd8_build_led_sysex(
    const NightVisionEngine *engine,
    uint8_t *out_56
);
uint32_t night_engine_ingest_gear_midi(
    NightVisionEngine *engine,
    int32_t gear_kind,
    const uint8_t *bytes,
    size_t len,
    double now_sec
);
bool night_engine_fill_minilab_telemetry(
    const NightVisionEngine *engine,
    NightMiniLabTelemetryC *out_telemetry
);
bool night_engine_fill_ceiling_overview_rgb(
    const NightVisionEngine *engine,
    uint8_t *out_rgb_336
);

#ifdef __cplusplus
}
#endif

#endif /* NIGHT_FFI_H */
