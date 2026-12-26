//! Streaming decoder. Interactive seeks coalesce to the newest requested time,
//! while the export thread waits for each specific frame. No video frame list.
use super::{Input, Request};
use eframe::egui;
use std::{
    io::Write,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    time::Duration,
};

#[cfg(any(test, target_os = "android"))]
#[path = "gif.rs"]
mod animation;
#[cfg(target_os = "android")]
enum Pipe {
    Video(crate::android::movie::Movie),
    Gif(Box<animation::Reader>),
}
#[cfg(not(target_os = "android"))]
use std::process::{Child, Command, Stdio};
#[cfg(not(target_os = "android"))]
struct Pipe(Child);
#[cfg(not(target_os = "android"))]
impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

enum File {
    Source(tempfile::NamedTempFile),
    Render(std::path::PathBuf),
}
impl File {
    fn path(&self) -> &std::path::Path {
        match self {
            Self::Source(file) => file.path(),
            Self::Render(path) => path,
        }
    }
}

#[path = "looping.rs"]
mod looping;

enum Movie {
    Stream(Stream),
    Gif(looping::Animation),
}
impl Movie {
    fn open(src: &Input) -> Result<Self, String> {
        if let Some(data) = src.uri.strip_prefix("data:image/gif;base64,") {
            return looping::Animation::new(crate::media::raw(data)?, src.size, src.fps)
                .map(Self::Gif);
        }
        Stream::new(src).map(Self::Stream)
    }
    fn read(&mut self, frame: u64) -> Result<egui::ColorImage, String> {
        match self {
            Self::Stream(s) => s.read(frame),
            Self::Gif(g) => g.read(frame),
        }
    }
}

struct Stream {
    file: File,
    pipe: Option<Pipe>,
    size: [usize; 2],
    #[cfg(not(target_os = "android"))]
    next: u64,
    fps: f64,
    picture_last: u64,
    #[cfg(target_os = "android")]
    constant_fps: f64,
}

impl Stream {
    #[cfg(target_os = "android")]
    fn read(&mut self, frame: u64) -> Result<egui::ColorImage, String> {
        if self.pipe.is_none() {
            let path = self.file.path();
            self.pipe = Some(if path.extension().is_some_and(|ext| ext == "gif") {
                Pipe::Gif(Box::new(animation::Reader::open(path, self.size)?))
            } else {
                Pipe::Video(crate::android::movie::Movie::reader(
                    path,
                    self.size,
                    self.constant_fps,
                )?)
            });
        }
        let at = (frame.min(self.picture_last) as f64 * 1_000_000. / self.fps).round() as i64;
        let video = match self.pipe.as_mut().unwrap() {
            Pipe::Gif(reader) => return reader.read(at),
            Pipe::Video(video) => video,
        };
        let mut image = egui::ColorImage::filled(self.size, egui::Color32::TRANSPARENT);
        video.transfer(at, bytemuck::cast_slice_mut(image.pixels_mut()))?;
        Ok(image)
    }

    fn new(src: &Input) -> Result<Self, String> {
        let bytes = crate::media::bytes(&src.uri)?;
        let info = crate::media::mp4::probe(&bytes)?;
        let mut file = tempfile::Builder::new()
            .prefix("exo-video-")
            .suffix(".mp4")
            .tempfile()
            .map_err(|e| e.to_string())?;
        file.write_all(&bytes)
            .and_then(|_| file.flush())
            .map_err(|e| e.to_string())?;
        Ok(Self {
            file: File::Source(file),
            pipe: None,
            size: src.size.map(|v| v as usize),
            #[cfg(not(target_os = "android"))]
            next: 0,
            fps: src.fps,
            #[cfg(target_os = "android")]
            constant_fps: info.constant_fps,
            picture_last: ((info.picture_ms as f64 * src.fps / 1000.).ceil() as u64)
                .saturating_sub(1),
        })
    }

    #[cfg(not(target_os = "android"))]
    fn start(&mut self, frame: u64) -> Result<(), String> {
        self.pipe = None;
        // A short preroll preserves the previous source frame on fractional seeks.
        self.next = frame.saturating_sub(4);
        let start = self.next as f64 / self.fps;
        let [w, h] = self.size;
        // A movie's final AAC packet can outlast the video by a few ticks.
        // Hold the last picture at the boundary instead of dropping the export.
        let filter=format!("fps=fps={:.8}:start_time=0:round=up:eof_action=pass,tpad=stop_mode=clone:stop_duration=1,scale={w}:{h}:flags=bilinear,setsar=1,format=rgba",self.fps);
        let mut command = Command::new("ffmpeg");
        command.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
        ]);
        let seek = format!("{start:.8}");
        let path = self.file.path();
        if path.extension().is_some_and(|ext| ext == "gif") {
            command
                .args(["-f", "gif", "-ignore_loop", "1", "-i"])
                .arg(path)
                .args(["-ss", &seek]);
        } else {
            command
                .args([
                    "-f",
                    "mov",
                    "-enable_drefs",
                    "0",
                    "-use_absolute_path",
                    "0",
                    "-ss",
                    &seek,
                    "-i",
                ])
                .arg(path);
        }
        let child = command
            .args([
                "-map", "0:v:0", "-an", "-sn", "-dn", "-vf", &filter, "-threads", "1", "-pix_fmt",
                "rgba", "-f", "rawvideo", "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("FFmpeg is required to decode MP4 video. {e}"))?;
        self.pipe = Some(Pipe(child));
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    fn read(&mut self, frame: u64) -> Result<egui::ColorImage, String> {
        let frame = frame.min(self.picture_last);
        if self.pipe.is_none() || frame < self.next || frame - self.next > 24 {
            self.start(frame)?
        }
        let output = self
            .pipe
            .as_mut()
            .and_then(|p| p.0.stdout.as_mut())
            .ok_or("Could not open the MP4 decoder")?;
        let image = exoalight_raster::read_rgba(self.size, output, frame - self.next + 1).map_err(
            |_| "Could not decode this frame. Check the video stream and FFmpeg installation.",
        )?;
        self.next = frame + 1;
        Ok(image)
    }
}

type Ready = Result<(u64, egui::ColorImage), String>;
struct Worker {
    tx: SyncSender<u64>,
    rx: Receiver<Ready>,
    pending: bool,
}

impl Worker {
    fn new(
        open: impl FnOnce() -> Result<Movie, String> + Send + 'static,
        ctx: egui::Context,
    ) -> Result<Self, String> {
        let (tx, requests) = mpsc::sync_channel(1);
        let (results, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("exo-video".into())
            .spawn(move || {
                let mut stream = match open() {
                    Ok(stream) => stream,
                    Err(e) => {
                        let _ = results.send(Err(e));
                        ctx.request_repaint();
                        return;
                    }
                };
                loop {
                    let frame = if matches!(&stream, Movie::Stream(s) if s.pipe.is_some()) {
                        match requests.recv_timeout(Duration::from_secs(3)) {
                            Ok(frame) => frame,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                if let Movie::Stream(s) = &mut stream {
                                    s.pipe = None;
                                }
                                continue;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    } else {
                        let Ok(frame) = requests.recv() else { return };
                        frame
                    };
                    let result = stream.read(frame).map(|img| (frame, img));
                    let failed = result.is_err();
                    if results.send(result).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                    if failed {
                        return;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            tx,
            rx,
            pending: false,
        })
    }
}

enum Source {
    Direct(Movie),
    Async(Worker),
}
pub(crate) struct Decoder {
    source: Source,
    current: Option<u64>,
}
impl Decoder {
    pub(super) fn new(src: &Input, ctx: &egui::Context, exact: bool) -> Result<Self, String> {
        let source = if exact {
            Source::Direct(Movie::open(src)?)
        } else {
            let src = src.clone();
            Source::Async(Worker::new(move || Movie::open(&src), ctx.clone())?)
        };
        Ok(Self {
            source,
            current: None,
        })
    }
    // Preview the encoded file directly, including files larger than the import
    // limit. One coalescing worker and a single queued frame per preview.
    pub(crate) fn preview(
        ctx: &egui::Context,
        path: std::path::PathBuf,
        size: [usize; 2],
        fps: f64,
        duration: f64,
    ) -> Result<Self, String> {
        let worker = Worker::new(
            move || {
                Ok(Movie::Stream(Stream {
                    file: File::Render(path),
                    pipe: None,
                    size,
                    #[cfg(not(target_os = "android"))]
                    next: 0,
                    fps,
                    #[cfg(target_os = "android")]
                    constant_fps: 0.,
                    picture_last: ((duration * fps).ceil() as u64).saturating_sub(1),
                }))
            },
            ctx.clone(),
        )?;
        Ok(Self {
            source: Source::Async(worker),
            current: None,
        })
    }

    pub(super) fn frame(
        &mut self,
        req: &Request,
        _ctx: &egui::Context,
    ) -> Result<Option<egui::ColorImage>, String> {
        self.frame_at(req.seconds, req.source.fps, req.playing, req.speed)
    }

    pub(crate) fn frame_at(
        &mut self,
        seconds: f64,
        fps: f64,
        playing: bool,
        _speed: f32,
    ) -> Result<Option<egui::ColorImage>, String> {
        let frame = (seconds * fps + 0.0001).floor() as u64;
        match &mut self.source {
            Source::Direct(stream) => {
                if self.current == Some(frame) {
                    return Ok(None);
                }
                let image = stream.read(frame)?;
                self.current = Some(frame);
                Ok(Some(image))
            }
            Source::Async(worker) => {
                let mut image = None;
                match worker.rx.try_recv() {
                    Ok(result) => {
                        worker.pending = false;
                        let (n, img) = result?;
                        // Present progress toward a moving scrub target. At rest,
                        // keep requesting until the exact frame arrives.
                        // A slow Android seek may take longer than 250 ms. Never
                        // discard a newer picture solely because playback advanced.
                        if n == frame
                            || self.current.is_none_or(|old| {
                                n.abs_diff(frame) < old.abs_diff(frame) && (!playing || n <= frame)
                            })
                        {
                            self.current = Some(n);
                            image = Some(img);
                        }
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => {
                        return Err("The video decoder stopped".into())
                    }
                }
                if !worker.pending && self.current != Some(frame) {
                    worker
                        .tx
                        .try_send(frame)
                        .map_err(|_| "Cannot request the next video frame")?;
                    worker.pending = true;
                }
                Ok(image)
            }
        }
    }
}

#[test]
fn slow_decoder_keeps_moving_and_catches_up_after_a_seek() {
    let (tx, requests) = mpsc::sync_channel(1);
    let (answers, rx) = mpsc::sync_channel(1);
    let mut decoder = Decoder {
        source: Source::Async(Worker {
            tx,
            rx,
            pending: true,
        }),
        current: Some(0),
    };
    let answer = |frame| {
        answers
            .send(Ok((
                frame,
                egui::ColorImage::filled([1, 1], egui::Color32::RED),
            )))
            .unwrap()
    };
    answer(1);
    assert!(decoder.frame_at(1., 30., true, 1.).unwrap().is_some());
    assert_eq!(requests.recv().unwrap(), 30);
    answer(30);
    assert!(decoder.frame_at(0., 30., false, 1.).unwrap().is_none());
    assert_eq!(requests.recv().unwrap(), 0);
    answer(0);
    assert!(decoder.frame_at(0., 30., false, 1.).unwrap().is_some());
    assert_eq!(decoder.current, Some(0));
}
