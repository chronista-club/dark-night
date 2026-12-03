// Action: mem_1CheU7x8uXqDQ31RkyHHeg
// Spec: docs/spec/04-floor-burst-resonance.md (REQ-M2B-003)

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dark_night::burst_bridge::{
    AUDIO_FEED_CHANNEL, BurstUiNotification, CONTROL_CHANNEL, METHOD_FEED_STATE, METHOD_JOIN,
    NAMESPACE, PROTOCOL_NAME, STATE_FEED_CHANNEL, spawn_floor_burst_bridge,
};
use dark_night::{LiveKeyCommand, apply_live_key_command};
use night_core::{
    BurstSlotUpdate, BurstSlotValue, BurstTempo, BurstTimeline, ControlSurfaceState, Lpd8Knob,
    SpaceBlueprint, TimeUs,
};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use unison::network::{MessageType, NetworkError, ProtocolServer, UnisonChannel};

fn encode_test_s24_chunk(
    seq: u64,
    begin_us: i64,
    sample_rate: u32,
    samples_i24: &[i32],
) -> Vec<u8> {
    let num_frames = (samples_i24.len() / 2) as u16;
    let mut out = Vec::with_capacity(32 + samples_i24.len() * 3);
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&begin_us.to_le_bytes());
    out.extend_from_slice(&0_i64.to_le_bytes());
    out.extend_from_slice(&num_frames.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.push(2);
    out.push(1);
    for &s in samples_i24 {
        let le = s.clamp(-8_388_608, 8_388_607).to_le_bytes();
        out.extend_from_slice(&le[0..3]);
    }
    out
}

#[tokio::test]
async fn req_m2b_003_quic_bridge_receives_resonance_and_feeds_camera_lighting_and_cue() {
    let received_feeds: Arc<Mutex<Vec<(String, i64, Value)>>> = Arc::new(Mutex::new(Vec::new()));
    let (joined_tx, mut joined_rx) = mpsc::unbounded_channel();

    let server = ProtocolServer::with_identity(PROTOCOL_NAME, "0.2.1", NAMESPACE);
    let feeds_clone = Arc::clone(&received_feeds);
    server
        .register_channel(CONTROL_CHANNEL, move |ctx, stream| {
            let feeds = Arc::clone(&feeds_clone);
            let joined_tx = joined_tx.clone();
            async move {
                let channel = UnisonChannel::new(stream);
                let mut rev = 10_u64;
                loop {
                    let msg = match channel.recv().await {
                        Ok(m) if m.msg_type == MessageType::Request => m,
                        Ok(_) => continue,
                        Err(err) if err.is_normal_close() => break Ok(()),
                        Err(err) => break Err(err),
                    };
                    match msg.method.as_str() {
                        METHOD_JOIN => {
                            let state_stream = ctx.open_server_stream(STATE_FEED_CHANNEL).await?;
                            let audio_stream = ctx.open_server_stream(AUDIO_FEED_CHANNEL).await?;

                            let mut slots = BTreeMap::new();
                            slots.insert(
                                ".energy".to_string(),
                                BurstSlotValue {
                                    rev: 1,
                                    at_time_us: TimeUs(2_000_000),
                                    at_beats: 0,
                                    value: json!({ "rms": 0.62, "peak": 0.88 }),
                                },
                            );
                            let reply = json!({
                                "self_diver_id": 1,
                                "presence_token": 42,
                                "divers": [],
                                "presence_rev": 1,
                                "timeline": BurstTimeline {
                                    tempo: Some(BurstTempo { micros_per_beat: 480_000 }), // 125 BPM
                                    beat_origin: 0,
                                    time_origin_us: TimeUs(2_000_000),
                                },
                                "slots": slots,
                                "history": Vec::<BurstSlotUpdate>::new(),
                            });
                            channel.send_response(msg.id, &msg.method, &reply).await?;

                            // Stream a live AudioChunk + a live `.cue` StateUpdate to DarkNight!
                            let raw_pcm = encode_test_s24_chunk(
                                1,
                                2_050_000,
                                48_000,
                                &[2_000_000, -2_000_000, 2_000_000, -2_000_000],
                            );
                            let _ = audio_stream.send_raw_frame(&raw_pcm).await;

                            let cue_update = BurstSlotUpdate {
                                slot: ".cue".to_string(),
                                entry: BurstSlotValue {
                                    rev: 2,
                                    at_time_us: TimeUs(2_050_000),
                                    at_beats: 0,
                                    value: json!({ "kind": "break", "label": "bridge-in" }),
                                },
                            };
                            let _ = state_stream
                                .send_raw_frame(&serde_json::to_vec(&cue_update).unwrap())
                                .await;

                            let _ = joined_tx.send((state_stream, audio_stream));
                        }
                        METHOD_FEED_STATE => {
                            let payload = msg
                                .payload_as_value()
                                .map_err(|e| NetworkError::Protocol(e.to_string()))?;
                            let slot = payload["slot"].as_str().unwrap_or_default().to_string();
                            let at_us = payload["at_time_us"].as_i64().unwrap_or_default();
                            let val = payload["value"].clone();
                            feeds.lock().unwrap().push((slot, at_us, val.clone()));
                            rev += 1;
                            channel
                                .send_response(
                                    msg.id,
                                    &msg.method,
                                    &json!({
                                        "entry": {
                                            "rev": rev,
                                            "at_time_us": at_us,
                                            "at_beats": 0,
                                            "value": val,
                                        }
                                    }),
                                )
                                .await?;
                        }
                        _ => {}
                    }
                }
            }
        })
        .await;

    let srv_handle = Arc::new(server)
        .listener("127.0.0.1:0")
        .spawn()
        .await
        .expect("spawn mock floor-burst QUIC server");
    let addr = srv_handle.local_addr();

    let kdl = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clubs/bunker.kdl"),
    )
    .expect("read bunker.kdl");
    let blueprint = SpaceBlueprint::parse_kdl(&kdl).expect("parse bunker.kdl");
    let mut surface = ControlSurfaceState::new();
    // Pre-join standalone cue press BEFORE connecting to floor-burst must NOT fire a spurious `.cue` on Join!
    apply_live_key_command(&mut surface, LiveKeyCommand::SendCue, TimeUs(10_000));
    let boot = Instant::now();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();

    let bridge = spawn_floor_burst_bridge(addr, blueprint, surface.clone(), boot, move |ev| {
        let _ = ev_tx.send(ev);
    });

    // Keep server streams alive once DarkNight joins
    let (_keep_state, _keep_audio) = tokio::time::timeout(Duration::from_secs(3), joined_rx.recv())
        .await
        .expect("join timeout")
        .expect("joined streams");

    // Wait until Connected event arrives
    tokio::time::timeout(Duration::from_secs(2), async {
        while let Some(ev) = ev_rx.recv().await {
            if matches!(ev, BurstUiNotification::Connected) {
                break;
            }
        }
    })
    .await
    .expect("connected notification");
    assert!(bridge.is_connected());

    // Give stream tasks a brief moment to ingest the live AudioChunk + `.cue` and initial baseline sync
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert!(
        received_feeds
            .lock()
            .unwrap()
            .iter()
            .all(|(s, _, _)| s != ".cue"),
        "pre-join SendCue must not be replayed on initial Join"
    );
    let now_us = TimeUs(boot.elapsed().as_micros() as i64);
    let action_playhead = bridge.playhead_at(now_us);
    assert!(
        action_playhead.0 >= 2_050_000,
        "playhead_at must return floor-burst clock domain when connected"
    );
    let res = bridge.sample_resonance(now_us);
    assert!(res.playhead_time_us.0 >= 2_050_000);
    assert!(res.energy_rms > 0.4);
    assert_eq!(res.pulse_bpm, Some(125.0));
    assert_eq!(res.cue_kind.as_deref(), Some("break"));

    // Perform camera switch + K1 turn + C key (`LiveKeyCommand::SendCue`) stamped with `action_playhead`!
    apply_live_key_command(&mut surface, LiveKeyCommand::Camera3, action_playhead);
    apply_live_key_command(&mut surface, LiveKeyCommand::SendCue, action_playhead);
    surface.turn_knob(Lpd8Knob::CeilingIntensity, 0.90);
    bridge.publish_surface(&surface);

    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            {
                let guard = received_feeds.lock().unwrap();
                let has_cam3 = guard
                    .iter()
                    .any(|(s, _, v)| s == "camera" && v["rig"] == "silhouette");
                let has_cue = guard
                    .iter()
                    .any(|(s, _, v)| s == ".cue" && v["label"] == "dark-night");
                let has_ceiling = guard.iter().any(|(s, _, _)| s == "ceiling");
                if has_cam3 && has_cue && has_ceiling {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .expect("DarkNight outbound FeedState updates received by floor-burst server");

    // Verify bounded fast drop (<450ms)
    let drop_start = Instant::now();
    drop(bridge);
    assert!(
        drop_start.elapsed() < Duration::from_millis(450),
        "bridge drop took {:?}",
        drop_start.elapsed()
    );
    let _ = srv_handle.shutdown().await;
}
