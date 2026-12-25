use super::*;
use crate::{
    audio,
    media::Asset,
    state::{BorderShadowEasing, ScalarKeyframe},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui;
use exoalight_shared::project::{FrameRate, Project};

const SILENT: &[u8] = include_bytes!("../server/tests/silent.mp4");

fn state(bytes: &[u8]) -> EditorState {
    let mut project = Project::new(
        "test",
        "Playback",
        160,
        120,
        FrameRate {
            numerator: 60,
            denominator: 1,
        },
    );
    project.duration_frames = 1;
    let mut s = EditorState::new(project, None);
    let url = format!("data:video/mp4;base64,{}", STANDARD.encode(bytes));
    Asset::from_url("Recording", &url)
        .unwrap()
        .insert(&egui::Context::default(), &mut s)
        .unwrap();
    s
}

// Test only the application's own mixer. Never open a physical audio device.
fn mixer(s: &EditorState) -> (Playback, rodio::mixer::MixerSource) {
    let (out, src) = device::Output::test_mixer();
    (
        Playback {
            project: s.project.id.clone(),
            output: Some(out),
            ..Default::default()
        },
        src,
    )
}

fn keyframe(time_sec: f32, value: f32) -> ScalarKeyframe {
    ScalarKeyframe { time_sec, value }
}

#[test]
fn audio_extract_mutes_the_video_and_undo_restores_one_track() {
    let pcm = audio::decode(SILENT.to_vec(), MAX_SAMPLES).unwrap();
    assert_eq!(
        pcm.samples.len(),
        22050 * 2,
        "AAC priming and padding must not lengthen the clip"
    );
    let mut s = state(SILENT);
    let original = s.layers[0].id.clone();
    let end = s.duration_sec;
    assert_eq!(cues(&s).count(), 1);
    let id = audio::extract(&mut s).unwrap();
    assert_eq!(s.duration_sec, end);
    assert_eq!(cues(&s).count(), 1);
    assert_eq!(cues(&s).next().unwrap().layer.id, id);
    assert!(s.layers[1].muted_audio);
    assert_eq!(s.layers[1].id, original);
    assert_eq!(s.layers[0].end_sec, s.layers[1].end_sec);
    let (peaks, pos, _) = audio::waveform(&s.project, &s.layers[0]).unwrap();
    assert!(!peaks.is_empty() && peaks.len() <= 1536 && pos == 0.);
    s.undo();
    assert_eq!(s.project.media.len(), 1);
    assert_eq!(s.project.tracks.len(), 1);
    assert_eq!(s.layers.len(), 1);
    assert!(!s.layers[0].muted_audio);
    assert_eq!(s.layers[0].id, original);
    s.redo();
    s.sync_project().unwrap();
    s.project.validate().unwrap();
    let reloaded = EditorState::new(s.project, None);
    assert!(audio::waveform(&reloaded.project, &reloaded.layers[0]).is_some());
    assert_eq!(cues(&reloaded).next().unwrap().layer.id, id);
}

#[test]
fn audio_ramps_use_integrated_source_positions_on_trim_and_split() {
    let mut s = state(SILENT);
    let id = audio::extract(&mut s).unwrap();
    let layer = &mut s.layers[0];
    layer.speed_keyframes = vec![keyframe(0.4, 0.5), keyframe(0., 1.5)];
    for (ease, seconds) in [
        (BorderShadowEasing::Linear, 0.4),
        (BorderShadowEasing::EaseIn, 0.4 * (1.5 - 1. / 3.)),
        (BorderShadowEasing::EaseOut, 0.4 * (1.5 - 2. / 3.)),
        (BorderShadowEasing::EaseInOut, 0.4),
    ] {
        layer.speed_easing = ease;
        let clock = audio::SourceClock::new(layer);
        assert!((clock.elapsed(0.4) - seconds).abs() < 0.00001);
        assert!(
            (0..44).all(|i| clock.elapsed((i + 1) as f64 / 100.) > clock.elapsed(i as f64 / 100.))
        );
    }
    layer.speed_easing = BorderShadowEasing::Linear;
    s.seek(0.2);
    assert!((cues(&s).next().unwrap().offset(0.2).unwrap() - 0.25).abs() < 0.0001);
    s.trim_selected_to_playhead(true);
    assert_eq!(cues(&s).next().unwrap().clip.source_in_ms, 250);
    s.seek(0.4);
    let expected = cues(&s).next().unwrap().offset(0.4).unwrap();
    assert!((expected - 0.4).abs() < 0.0001);
    s.split_at_playhead();
    let active: Vec<_> = cues(&s).filter(|c| c.offset(0.4).is_some()).collect();
    assert_eq!(active.len(), 1);
    assert_ne!(active[0].layer.id, id);
    assert_eq!(active[0].clip.source_in_ms, 400);
    assert!((active[0].offset(0.4).unwrap() - expected).abs() < 0.0001);
    s.sync_project().unwrap();
    s.project.validate().unwrap();
    s.undo();
    s.undo();
    assert_eq!(cues(&s).next().unwrap().clip.source_in_ms, 0);
}

#[test]
fn audio_mixer_tracks_rate_changes_pause_seek_mute_and_shared_reload() {
    let mut s = state(SILENT);
    let id = audio::extract(&mut s).unwrap();
    let (mut player, mut src) = mixer(&s);
    s.playing = true;
    player.update(Some(&mut s));
    let key = player.voices[&id].key.clone();
    let samples = player.clips[&key].audio.clone();
    assert_eq!(src.by_ref().take(4410 * 2).count(), 4410 * 2);
    assert!((player.advance(&s, 0.02) - 0.1).abs() < 0.001);
    s.seek(0.1);
    s.layers[0].speed = 2.;
    s.layers[0].speed_keyframes = vec![keyframe(0., 1.), keyframe(0.1, 2.)];
    player.update(Some(&mut s));
    assert_eq!(src.by_ref().take(2205 * 2).count(), 2205 * 2);
    assert!((player.voices[&id].source.position().unwrap() - 0.2).abs() < 0.001);
    s.layers[0].speed = 1.;
    s.layers[0].speed_keyframes.clear();
    s.seek(0.4);
    player.update(Some(&mut s));
    assert!((player.voices[&id].source.position().unwrap() - 0.4).abs() < 0.001);
    s.project
        .media
        .iter_mut()
        .for_each(|m| m.uri = Arc::from(m.uri.as_ref()));
    player.update(Some(&mut s));
    assert!(Arc::ptr_eq(&samples, &player.clips[&key].audio));
    s.layers[0].muted_audio = true;
    player.update(Some(&mut s));
    assert!(src.next().is_none() && player.voices.is_empty());
    s.layers[0].muted_audio = false;
    s.playing = false;
    player.update(Some(&mut s));
    assert!(player.voices.is_empty());
    s.playing = true;
    player.update(Some(&mut s));
    assert_eq!(player.voices.len(), 1);
    s.layers[0].visible = false;
    player.update(Some(&mut s));
    assert!(player.voices.is_empty());
    player.update(None);
    assert!(player.voices.is_empty() && player.clips.is_empty() && player.output.is_none());
}

#[test]
fn audio_rejects_oversize_and_invalid_sources_before_changing_state() {
    let mut s = state(SILENT);
    let old = s.project.clone();
    let undo = s.undo_stack.len();
    assert!(audio::insert(&mut s, "", vec![1, 2, 3], 0).is_err());
    assert_eq!(s.project, old);
    assert_eq!(s.undo_stack.len(), undo);
    assert!(audio::decode(SILENT.to_vec(), 1).is_err());
    assert!(audio::bytes("data:audio/mp4;base64,!!!!").is_err());
    assert!(audio::bytes("file:///tmp/song.m4a").is_err());
    assert!(audio::decode(vec![0; audio::LIMIT + 1], MAX_SAMPLES).is_err());
}

#[test]
fn audio_fixture_exact_extraction_and_measured_playback_gain_when_supplied() {
    let Some(path) = std::env::var_os("EXOALIGHT_MEDIA_FIXTURE") else {
        return;
    };
    let recording = std::fs::read(path).unwrap();
    let decoded = audio::decode(recording.clone(), MAX_SAMPLES).unwrap();
    assert_eq!((decoded.channels, decoded.rate), (2, 44100));
    let mut s = state(&recording);
    let id = audio::extract(&mut s).unwrap();
    let source = cues(&s).next().unwrap();
    assert_eq!(
        source.pcm(MAX_SAMPLES).unwrap().unwrap().samples,
        decoded.samples
    );
    let mut command = std::process::Command::new("ffmpeg");
    let input = audio::render::input(&mut command, &s).unwrap().unwrap();
    assert_eq!(std::fs::read(input.path()).unwrap(), source.data().unwrap());
    let mut audio_only = EditorState::new(
        Project::new(
            "audio-only",
            "Audio",
            64,
            64,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        ),
        None,
    );
    audio::insert(&mut audio_only, "Original audio", source.data().unwrap(), 0).unwrap();
    assert_eq!(audio_only.project.tracks[0].clips[0].duration_frames, 344);
    let (mut player, mut src) = mixer(&s);
    s.playing = true;
    player.update(Some(&mut s));
    // Keep the 112 ms of near-silence in the supplied source.
    let n = 11025 * 2;
    let first: Vec<_> = src.by_ref().take(n).collect();
    assert_eq!(first, decoded.samples[..n]);
    assert!(first.iter().any(|v| v.abs() > 0.01));
    s.seek(0.25);
    s.selected_mut().unwrap().volume = 50.;
    player.update(Some(&mut s));
    let second: Vec<_> = src.by_ref().take(n).collect();
    assert!(second
        .iter()
        .zip(&decoded.samples[n..2 * n])
        .all(|(a, b)| *a == *b * 0.5));
    assert_eq!(second.len(), n);
    s.seek(1.);
    player.update(Some(&mut s));
    assert!((player.voices[&id].source.position().unwrap() - 1.).abs() < 0.001);
    let jumped: Vec<_> = src.by_ref().take(n).collect();
    assert_eq!(jumped.len(), n);
    assert!(jumped
        .iter()
        .zip(&decoded.samples[88200..88200 + n])
        .all(|(a, b)| *a == *b * 0.5));
    s.selected_mut().unwrap().volume_keyframes = vec![keyframe(0., 0.), keyframe(1., 100.)];
    s.seek(0.);
    s.sync_project().unwrap();
    assert!(!s.project.tracks.iter().find(|t| t.id == id).unwrap().muted);
    let mut cmd = std::process::Command::new("ffmpeg");
    let temp = audio::render::input(&mut cmd, &s).unwrap().unwrap();
    assert!(cmd.get_args().any(|v| v == "f32le"));
    let data = std::fs::read(temp.path()).unwrap();
    let pcm: Vec<_> = data
        .chunks_exact(4)
        .map(|n| f32::from_le_bytes(n.try_into().unwrap()))
        .collect();
    assert_eq!(pcm[0], 0.);
    assert!(pcm[88200..90000]
        .iter()
        .zip(&decoded.samples[88200..90000])
        .all(|(a, b)| (*a - b.clamp(-1., 1.)).abs() < 0.0001));
}

#[test]
fn timing_source_bounds_reversible_trim_and_move() {
    use crate::state::timing::Edge;
    for audio in [false, true] {
        let mut s = state(SILENT);
        if audio {
            audio::extract(&mut s).unwrap();
        }
        let id = s.layers[0].id.clone();
        s.select_layer(Some(id.clone()));
        let last = s.frame(s.layers[0].end_sec);
        for (edge, delta, expect, ms) in [
            (Edge::End, -3, [0, last - 3], 0),
            (Edge::End, 1000, [0, last], 0),
            (Edge::Start, 6, [6, last], 100),
            (Edge::Move, 60, [66, last + 60], 100),
            (Edge::Start, -1000, [60, last + 60], 0),
        ] {
            s.begin_clip_drag(id.clone(), edge, 0., 60.);
            s.adjust_clip(delta, false);
            s.finish_clip_drag(false);
            let layer = &s.layers[0];
            assert_eq!([s.frame(layer.start_sec), s.frame(layer.end_sec)], expect);
            s.sync_project().unwrap();
            let track = s.project.tracks.iter().find(|t| t.id == id).unwrap();
            let clip = &track.clips[0];
            assert_eq!(clip.source_in_ms, ms);
            assert_eq!(clip.duration_frames, (expect[1] - expect[0]) as u64);
            s.project.validate().unwrap();
        }
    }
}

#[test]
fn timing_playback_accumulates_subframes() {
    let mut s = state(SILENT);
    s.project.tracks.clear();
    s.duration_sec = 2.;
    s.playing = true;
    let mut player = Playback::default();
    for n in 1..=120 {
        player.update(Some(&mut s));
        let t = player.advance(&s, 1. / 120.);
        s.seek(t);
        assert_eq!(s.frame(s.playhead_sec), n / 2);
    }
}

#[test]
fn timing_repeated_single_frame_trims_keep_original_source_clock() {
    let mut s = state(SILENT);
    let id = s.layers[0].id.clone();
    s.select_layer(Some(id.clone()));
    for f in (1..=24).chain((0..24).rev()) {
        s.seek_frame(f);
        s.trim_selected_to_playhead(true);
        let clip = &s.project.tracks[0].clips[0];
        assert_eq!(clip.source_in_ms, (f as f64 * 1000. / 60.).round() as u64);
        assert_eq!(clip.start_frame, f as u64);
    }
    assert_eq!(s.layers[0].start_sec, 0.);
}
