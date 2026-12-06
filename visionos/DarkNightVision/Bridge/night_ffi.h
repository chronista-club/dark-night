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

NightVisionEngine *night_engine_new(bool autoplay);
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

#ifdef __cplusplus
}
#endif

#endif /* NIGHT_FFI_H */
