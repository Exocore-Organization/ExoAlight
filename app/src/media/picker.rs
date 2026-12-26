//! Only user-selected files are exposed to the editor. No disk or gallery scan.
use super::{browser::Item, Asset, LIMIT, SIZE_ERROR};
use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) enum Pick {
    Visual(Asset),
    Audio(String, Vec<u8>),
    Library(Vec<Item>),
}

type ResultItem = Result<Option<Pick>, String>;
#[derive(Default)]
pub(crate) struct Picker {
    pending: Option<Receiver<ResultItem>>,
}

impl Picker {
    pub(crate) fn pick(&mut self, ctx: &egui::Context) {
        self.start(ctx, false, false)
    }

    pub(crate) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn poll(&mut self) -> Option<Result<Asset, String>> {
        self.next().map(|result| {
            result.and_then(|item| match item {
                Pick::Visual(asset) => Ok(asset),
                Pick::Audio(..) | Pick::Library(_) => Err("Choose a photo or video".into()),
            })
        })
    }

    pub(super) fn next(&mut self) -> Option<Result<Pick, String>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Could not open the file manager".into()),
        };
        self.pending = None;
        result.transpose()
    }

    pub(super) fn start(&mut self, ctx: &egui::Context, audio: bool, multiple: bool) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        #[cfg(not(target_os = "android"))]
        let (title, extensions): (&str, &[&str]) = if audio {
            ("Choose audio", &["mp3", "m4a"])
        } else {
            (
                "Choose a photo or video",
                &["mp4", "png", "jpg", "jpeg", "webp", "bmp", "gif"],
            )
        };
        let done = move |result: ResultItem| {
            let _ = tx.send(result);
            ctx.request_repaint();
        };
        std::thread::spawn(move || {
            use std::io::Read;
            let read = || -> ResultItem {
                #[cfg(target_os = "android")]
                let files = crate::android::pick(if audio { "audio" } else { "media" }, multiple)?;
                #[cfg(target_os = "android")]
                let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
                #[cfg(target_os = "android")]
                if paths.is_empty() {
                    return Ok(None);
                }
                #[cfg(not(target_os = "android"))]
                let paths = {
                    let chooser = rfd::FileDialog::new()
                        .set_title(title)
                        .add_filter(title, extensions);
                    let paths = if multiple {
                        chooser.pick_files()
                    } else {
                        chooser.pick_file().map(|p| vec![p])
                    };
                    let Some(paths) = paths else { return Ok(None) };
                    paths
                };
                let mut selection = Selection::new(paths.len())?;
                for path in paths {
                    let name = path.file_name().and_then(|v| v.to_str()).unwrap_or("Media");
                    let metadata = std::fs::metadata(&path).map_err(|e| e.to_string())?;
                    if !metadata.is_file() {
                        return Err("Choose a regular file".into());
                    }
                    selection.check(metadata.len())?;
                    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
                    let mut data = Vec::with_capacity(metadata.len() as usize);
                    file.take(selection.remaining as u64 + 1)
                        .read_to_end(&mut data)
                        .map_err(|e| e.to_string())?;
                    selection.push(name, data, audio)?;
                }
                Ok(selection.finish())
            };
            done(read());
        });
    }
}

// One choice preserves direct insertion. Multiple choices populate View All,
// so the editor doesn't stack an arbitrary number of clips at one playhead.
// Keep compressed data only and enforce an aggregate limit before every read.
struct Selection {
    batch: bool,
    remaining: usize,
    selected: Option<Pick>,
}

impl Selection {
    fn new(count: usize) -> Result<Self, String> {
        if count > 16 {
            return Err("Choose up to 16 files at a time".into());
        }
        Ok(Self {
            batch: count > 1,
            remaining: LIMIT,
            selected: None,
        })
    }

    fn check(&self, size: u64) -> Result<(), String> {
        if size == 0 || size > self.remaining as u64 {
            return Err(if self.batch {
                "Choose up to 20 MiB total, without empty files"
            } else {
                SIZE_ERROR
            }
            .into());
        }
        Ok(())
    }

    fn push(&mut self, name: &str, bytes: Vec<u8>, audio: bool) -> Result<(), String> {
        self.check(bytes.len() as u64)?;
        self.remaining -= bytes.len();
        let picked = if audio {
            Pick::Audio(name.chars().take(180).collect(), bytes)
        } else {
            Pick::Visual(Asset::read(name, bytes)?)
        };
        if self.batch {
            let entry = Item::stage(picked)?;
            if let Pick::Library(items) = self
                .selected
                .get_or_insert_with(|| Pick::Library(Vec::new()))
            {
                items.push(entry);
            }
        } else {
            self.selected = Some(picked);
        }
        Ok(())
    }

    fn finish(self) -> Option<Pick> {
        self.selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CLIP: &[u8] = include_bytes!("../server/tests/silent.mp4");

    #[test]
    fn gallery_picker_keeps_single_file_creation_separate_from_browsing() {
        let mut single = Selection::new(1).unwrap();
        single.push("first.mp4", CLIP.to_vec(), false).unwrap();
        assert!(matches!(single.finish(), Some(Pick::Visual(_))));
        let mut batch = Selection::new(2).unwrap();
        batch.push("first.mp4", CLIP.to_vec(), false).unwrap();
        assert!(batch.check(LIMIT as u64).is_err());
        batch.push("second.mp4", CLIP.to_vec(), false).unwrap();
        assert!(matches!(batch.finish(),Some(Pick::Library(items)) if items.len()==2));
        assert!(Selection::new(17).is_err());
        assert!(Selection::new(1).unwrap().check(0).is_err());
        assert!(Selection::new(0).unwrap().finish().is_none());
    }
}
