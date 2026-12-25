//! Native equivalent of tools/export_timing.py and the frame-count check in
//! tools/export_check.py. Use a new output path for each run.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use exoalight_shared::project::FrameRate;

#[test]
#[ignore = "needs FFmpeg and EXOALIGHT_BENCH_OUTPUT"]
fn measure_native_export() {
    let path = std::path::PathBuf::from(std::env::var_os("EXOALIGHT_BENCH_OUTPUT").unwrap());
    let mut p = Project::new(
        "benchmark",
        "Export benchmark",
        1280,
        720,
        FrameRate {
            numerator: 30,
            denominator: 1,
        },
    );
    p.duration_frames = 30;
    let mut s = EditorState::new(p, None);
    if let Some(file) = std::env::var_os("EXOALIGHT_MEDIA_FIXTURE") {
        let url = format!(
            "data:video/mp4;base64,{}",
            STANDARD.encode(std::fs::read(file).unwrap())
        );
        let asset = crate::media::Asset::from_url("video.mp4", &url).unwrap();
        asset.insert(&egui::Context::default(), &mut s).unwrap();
        s.layers[0].end_sec = 1.;
    }
    s.add_layer(
        crate::state::LayerKind::Shape,
        "Card",
        "Rectangle",
        egui::Color32::from_rgb(242, 55, 112),
    );
    for (time_sec, x, angle) in [(0., 0.3, -12.), (1., 0.7, 12.)] {
        s.layers[0]
            .transform_keyframes
            .push(crate::state::TransformKeyframe {
                channel: Default::default(),
                curve: None,
                time_sec,
                shape: "Rectangle".into(),
                position: [x, 0.5],
                z: 0.,
                scale: [0.4, 0.4],
                rotation: angle,
                rotation_x: 0.,
                rotation_y: 0.,
                skew_x: 0.,
                skew_y: 0.,
                aspect_lock: false,
            });
    }
    s.duration_sec = 1.;
    s.sync_project().unwrap();
    assert_eq!(s.project.duration_frames, 30);
    let start = std::time::Instant::now();
    native::write_frames(s.project, Format::Mp4, &path, |_| Ok(())).unwrap();
    let elapsed = start.elapsed().as_secs_f64();
    eprintln!(
        "30 frames in {elapsed:.3}s, {:.2} fps, {:.2}x real time",
        30. / elapsed,
        1. / elapsed
    );
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        eprintln!(
            "{}",
            status
                .lines()
                .find(|l| l.starts_with("VmHWM:"))
                .unwrap_or("")
        );
    }
    let frames = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=nb_read_frames",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&frames.stdout).trim(), "30");
}
