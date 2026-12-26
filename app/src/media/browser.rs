//! Show only media the user has explicitly shared with this project.
//! Files routes directly to the platform's picker.
use super::{picker::Pick, video::Posters, Asset, Picker};
use crate::{
    audio,
    state::{AddSubTab, EditorState, InspectorTab},
    theme,
    widgets::{self, Icon},
};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use exoalight_shared::project::{Clip, MediaKind, MediaRef, Project, Rational, Track, TrackKind};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct Browser {
    picker: Picker,
    page: Option<Page>,
    query: String,
    error: Option<String>,
    tags: HashMap<String, Tags>,
    audition: Option<Preview>,
    posters: Posters,
    recent: VecDeque<Item>,
    last_media: (usize, String),
}

#[derive(Clone, Debug, PartialEq)]
enum Page {
    Media,
    Audio,
    Songs,
    Groups(usize),
    Tracks(usize, String),
}

impl Page {
    fn back(&self) -> Option<Self> {
        match self {
            Self::Media | Self::Audio => None,
            Self::Songs | Self::Groups(_) => Some(Self::Audio),
            Self::Tracks(i, _) => Some(Self::Groups(*i)),
        }
    }
    fn title(&self) -> &str {
        match self {
            Self::Media => "Media",
            Self::Audio => "Audio",
            Self::Songs => "Songs",
            Self::Groups(i) => GROUPS[*i],
            Self::Tracks(_, v) => v,
        }
    }
}
const GROUPS: [&str; 3] = ["Albums", "Artists", "Genres"];
struct Tags([String; 3]);

impl Tags {
    fn read(media: &MediaRef) -> Self {
        use symphonia::core::{io::MediaSourceStream, meta::StandardTagKey, probe::Hint};
        let mut tags = [
            "Unknown album".into(),
            "Unknown artist".into(),
            "Unknown genre".into(),
        ];
        let Ok(bytes) = audio::bytes(&media.uri) else {
            return Self(tags);
        };
        let src = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
        if let Ok(mut reader) = symphonia::default::get_probe().format(
            &Hint::new(),
            src,
            &Default::default(),
            &Default::default(),
        ) {
            for meta in [reader.metadata.get(), Some(reader.format.metadata())]
                .into_iter()
                .flatten()
            {
                if let Some(rev) = meta.current() {
                    for tag in rev.tags() {
                        let index = match tag.std_key {
                            Some(StandardTagKey::Album) => 0,
                            Some(StandardTagKey::Artist | StandardTagKey::AlbumArtist) => 1,
                            Some(StandardTagKey::Genre) => 2,
                            _ => continue,
                        };
                        if let symphonia::core::meta::Value::String(v) = &tag.value {
                            if !v.trim().is_empty() {
                                tags[index] = v.trim().chars().take(128).collect()
                            }
                        }
                    }
                }
            }
        }
        Self(tags)
    }
}

struct Preview {
    id: String,
    state: Box<EditorState>,
    player: audio::Playback,
    last: std::time::Instant,
}
impl Preview {
    fn project() -> Project {
        Project::new(
            "preview",
            "Preview",
            1,
            1,
            exoalight_shared::project::FrameRate {
                numerator: 1000,
                denominator: 1,
            },
        )
    }
    fn new(item: &Item) -> Option<Self> {
        let ms = item.media.duration_ms?.max(1);
        let mut project = Self::project();
        project.duration_frames = ms;
        project.tracks.push(Track {
            id: "preview-track".into(),
            name: item.name.clone(),
            kind: TrackKind::Audio,
            hidden: false,
            muted: false,
            clips: vec![Clip {
                id: "preview-clip".into(),
                media_id: item.media.id.clone(),
                start_frame: 0,
                duration_frames: ms,
                source_in_ms: 0,
                source_out_ms: Some(ms),
                playback_speed: Rational::ONE,
                reverse: false,
                effects: Vec::new(),
                keyframes: Default::default(),
            }],
        });
        project.media.push(item.media.clone());
        let mut state = Box::new(EditorState::new(project, None));
        state.playing = true;
        let mut player = audio::Playback::default();
        player.update(Some(&mut state));
        Some(Self {
            id: item.media.id.clone(),
            state,
            player,
            last: std::time::Instant::now(),
        })
    }
}

impl Browser {
    pub(crate) fn busy(&self) -> bool {
        self.picker.busy() || self.page.is_some()
    }
    fn open(&mut self, page: Option<Page>) {
        self.page = page;
        self.query.clear();
        self.error = None;
        self.audition = None;
    }
    fn pick(&mut self, ctx: &egui::Context, audio: bool) {
        self.audition = None;
        self.error = None;
        self.picker.start(ctx, audio, true);
    }
    // Recent files live only for this editing session. The saved document
    // and its ZIP still contain only the assets added to the timeline.
    fn remember(&mut self, item: Item) {
        self.recent
            .retain(|old| old.media.id != item.media.id && old.media.uri != item.media.uri);
        self.recent.push_front(item);
        let mut total = 0;
        self.recent.truncate(24);
        self.recent.retain(|it| {
            total += it.media.uri.len();
            total <= 32 * 1024 * 1024
        });
    }
    fn observe(&mut self, s: &EditorState) {
        let count = s.project.media.len();
        let last = s.project.media.last().map_or("", |m| m.id.as_str());
        if self.last_media.0 == count && self.last_media.1 == last {
            return;
        }
        self.last_media = (count, last.into());
        for mut item in project_items(s, None, 24).into_iter().rev() {
            if self.recent.iter().any(|r| r.media.id == item.media.id) {
                continue;
            }
            if item.media.kind == MediaKind::Audio {
                item.wave = peaks(&s.project, &item.media.id);
            }
            self.remember(item);
        }
    }
    fn choose(&mut self, ctx: &egui::Context, s: &mut EditorState, result: Result<Pick, String>) {
        let result = match result {
            Ok(Pick::Library(items)) => {
                let audio = items
                    .first()
                    .is_some_and(|i| i.media.kind == MediaKind::Audio);
                for item in items.into_iter().rev() {
                    if !s.project.media.iter().any(|m| m.uri == item.media.uri) {
                        self.remember(item)
                    }
                }
                self.open(Some(if audio { Page::Songs } else { Page::Media }));
                return;
            }
            Ok(Pick::Visual(asset)) => asset.insert(ctx, s),
            Ok(Pick::Audio(name, bytes)) => {
                audio::insert(s, &name, bytes, (s.playhead_sec * s.fps()).round() as u64)
            }
            Err(e) => Err(e),
        };
        self.imported(s, result);
    }
    fn imported(&mut self, s: &mut EditorState, result: Result<String, String>) {
        match result {
            Ok(_) => self.open(None),
            Err(e) => {
                s.status = Some(e.clone());
                self.error = Some(e);
            }
        }
    }
}

pub(crate) fn poll(ctx: &egui::Context, s: &mut EditorState) {
    let mut browser = std::mem::take(&mut s.media_browser);
    if let Some(result) = browser.picker.next() {
        browser.choose(ctx, s, result);
    }
    browser.observe(s);
    let visible = browser.page == Some(Page::Media)
        || s.inspector_open && s.tab == InspectorTab::Add && s.add_tab == AddSubTab::Media;
    browser.posters.poll(ctx, visible && !s.playing);
    s.media_browser = browser;
    let Some(preview) = &mut s.media_browser.audition else {
        return;
    };
    let now = std::time::Instant::now();
    let time = preview.player.advance(
        &preview.state,
        now.duration_since(preview.last).as_secs_f32(),
    );
    preview.last = now;
    if time >= preview.state.duration_sec || s.playing || preview.state.status.is_some() {
        s.media_browser.error = preview.state.status.take();
        s.media_browser.audition = None;
        return;
    }
    preview.state.seek(time);
    preview.player.update(Some(&mut preview.state));
    ctx.request_repaint_after(std::time::Duration::from_millis(32));
}

#[derive(Clone)]
pub(super) struct Item {
    media: MediaRef,
    name: String,
    layer: String,
    wave: Option<Arc<[u8]>>,
}

fn peaks(project: &Project, id: &str) -> Option<Arc<[u8]>> {
    let data = project
        .metadata
        .get(&format!("exoalign.audio.peaks.{id}"))?
        .as_array()?;
    Some(
        data.iter()
            .take(1536)
            .map(|v| v.as_u64().unwrap_or_default().min(255) as u8)
            .collect(),
    )
}

impl Item {
    pub(super) fn stage(pick: Pick) -> Result<Self, String> {
        match pick {
            Pick::Visual(asset) => Ok(Self {
                name: asset.name,
                media: MediaRef {
                    id: crate::state::unique_id("shelf"),
                    kind: if asset.duration_ms.is_some() {
                        MediaKind::Video
                    } else {
                        MediaKind::Image
                    },
                    uri: asset.uri,
                    duration_ms: asset.duration_ms,
                    width: Some(asset.width),
                    height: Some(asset.height),
                    checksum_sha256: None,
                },
                layer: String::new(),
                wave: None,
            }),
            Pick::Audio(name, bytes) => {
                // Build the same validated waveform and duration as a real
                // import, without touching the editor or its undo history.
                let mut tmp = EditorState::new(Preview::project(), None);
                audio::insert(&mut tmp, &name, bytes, 0)?;
                let media = tmp.project.media.pop().ok_or("Missing audio")?;
                let wave = peaks(&tmp.project, &media.id);
                Ok(Self {
                    media,
                    name,
                    layer: String::new(),
                    wave,
                })
            }
            Pick::Library(_) => Err("Choose a media file".into()),
        }
    }
}

fn accepts(kind: MediaKind, audio: bool) -> bool {
    if audio {
        kind == MediaKind::Audio
    } else {
        matches!(kind, MediaKind::Image | MediaKind::Video)
    }
}

fn project_items(s: &EditorState, audio: Option<bool>, limit: usize) -> Vec<Item> {
    let mut tracks = HashMap::new();
    for track in &s.project.tracks {
        if let Some(clip) = track.clips.first() {
            if s.image_previews.contains_key(&track.id) {
                tracks.insert(clip.media_id.as_str(), track);
            } else {
                tracks.entry(clip.media_id.as_str()).or_insert(track);
            }
        }
    }
    s.project
        .media
        .iter()
        .rev()
        .filter(|m| m.kind != MediaKind::Generated && audio.is_none_or(|a| accepts(m.kind, a)))
        .filter_map(|m| {
            let track = tracks.get(m.id.as_str())?;
            Some(Item {
                media: m.clone(),
                name: track.name.clone(),
                layer: track.id.clone(),
                wave: None,
            })
        })
        .take(limit)
        .collect()
}

fn items(s: &EditorState, b: &Browser, audio: bool) -> Vec<Item> {
    let current = project_items(s, Some(audio), usize::MAX);
    let ids: HashSet<_> = current.iter().map(|i| i.media.id.as_str()).collect();
    let mut rows: Vec<_> = b
        .recent
        .iter()
        .filter(|i| accepts(i.media.kind, audio) && !ids.contains(i.media.id.as_str()))
        .cloned()
        .collect();
    rows.extend(current);
    rows
}
fn add(ctx: &egui::Context, s: &mut EditorState, browser: &mut Browser, item: &Item) {
    let result = match item.media.kind {
        MediaKind::Audio => audio::bytes(&item.media.uri).and_then(|bytes| {
            audio::insert(
                s,
                &item.name,
                bytes,
                (s.playhead_sec * s.fps()).round() as u64,
            )
        }),
        MediaKind::Video | MediaKind::Image => {
            let data = if item.media.kind == MediaKind::Video {
                super::bytes(&item.media.uri)
            } else {
                item.media
                    .uri
                    .strip_prefix("data:image/")
                    .and_then(|url| url.split_once(','))
                    .ok_or_else(|| "Reopen this image with Files".to_string())
                    .and_then(|(_, v)| super::raw(v))
            };
            data.and_then(|bytes| Asset::read(&item.name, bytes))
                .and_then(|asset| asset.insert(ctx, s))
        }
        _ => Err("Select a local file".into()),
    };
    browser.imported(s, result);
}

fn clock(ms: u64, detail: bool) -> String {
    let mut label = format!("{:02}:{:02}", ms / 60000, ms / 1000 % 60);
    if detail {
        label.push_str(&format!(":{:03}", ms % 1000))
    }
    label
}

fn square(p: &egui::Painter, r: Rect, d: f32, icon: Icon, c: Color32) {
    widgets::paint_icon(
        p,
        icon,
        Rect::from_center_size(r.center(), Vec2::splat(d)),
        c,
    );
}
fn plus(p: &egui::Painter, center: Pos2, r: f32, c: Color32) {
    for delta in [Vec2::X * r, Vec2::Y * r] {
        p.line_segment([center - delta, center + delta], Stroke::new(1.8, c));
    }
}
fn audio_art(p: &egui::Painter, r: Rect, item: &Item, s: &EditorState) {
    let accent = match item.media.id.bytes().last().unwrap_or(0) % 3 {
        0 => Color32::from_rgb(96, 52, 135),
        1 => Color32::from_rgb(160, 74, 131),
        _ => Color32::from_rgb(87, 64, 154),
    };
    let mut gradient = egui::Mesh::default();
    gradient.colored_vertex(r.left_top(), Color32::from_rgb(40, 49, 99));
    gradient.colored_vertex(r.right_top(), Color32::from_rgb(32, 133, 160));
    gradient.colored_vertex(r.right_bottom(), Color32::from_rgb(38, 50, 101));
    gradient.colored_vertex(r.left_bottom(), accent);
    gradient.add_triangle(0, 1, 2);
    gradient.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(gradient));
    let peaks = s
        .project
        .metadata
        .get(&format!("exoalign.audio.peaks.{}", item.media.id))
        .and_then(|v| v.as_array());
    let n = (r.width() / 1.5).max(1.) as usize;
    for i in 0..n {
        let x = r.left() + (i as f32 + 0.5) * r.width() / n as f32;
        let v = peaks
            .and_then(|v| v.get(i * v.len() / n))
            .and_then(|v| v.as_u64())
            .or_else(|| {
                item.wave
                    .as_ref()
                    .and_then(|v| v.get(i * v.len() / n))
                    .map(|x| u64::from(*x))
            })
            .unwrap_or(0);
        let a = (r.height() * 0.18 * v.min(255) as f32 / 255.).max(0.5);
        p.vline(
            x,
            r.center().y - a..=r.center().y + a,
            Stroke::new(0.85, Color32::from_white_alpha(194)),
        );
    }
}
fn brief(name: &str, cap: usize) -> String {
    if name.chars().count() <= cap {
        return name.to_string();
    }
    let half = cap.saturating_sub(1) / 2;
    format!(
        "{}…{}",
        name.chars().take(half).collect::<String>(),
        name.chars()
            .skip(name.chars().count() - half)
            .collect::<String>()
    )
}
fn card(ui: &mut egui::Ui, r: Rect, s: &EditorState, item: &Item, posters: &mut Posters) -> bool {
    let p = ui.painter_at(r);
    let palette = theme::palette();
    let audio = item.media.kind == MediaKind::Audio;
    let video = item.media.kind == MediaKind::Video;
    let white = Color32::WHITE;
    let resp = ui.interact(
        r,
        ui.make_persistent_id(("asset", &item.media.id)),
        Sense::click(),
    );
    if ui.is_rect_visible(r) {
        if audio {
            audio_art(&p, r, item, s);
            let size = (r.width() * 0.14).clamp(8., 12.);
            p.text(
                r.min + Vec2::splat(4.),
                Align2::LEFT_TOP,
                brief(&item.name, (r.width() / (size * 0.55)) as usize),
                theme::font_medium(size),
                white,
            );
            p.text(
                r.min + Vec2::new(4., size + 6.),
                Align2::LEFT_TOP,
                clock(item.media.duration_ms.unwrap_or_default(), false),
                theme::font_regular(size * 0.85),
                white,
            );
            plus(
                &p,
                r.center_bottom() - Vec2::Y * (r.height() * 0.15),
                6.,
                white,
            );
        } else {
            p.rect_filled(r, 0., palette.surface);
            let texture = s
                .image_previews
                .get(&item.layer)
                .map(|(t, d)| (t.id(), *d))
                .or_else(|| {
                    posters.lookup(ui.ctx(), &item.media, !s.playing).map(|id| {
                        (
                            id,
                            [
                                item.media.width.unwrap_or(1),
                                item.media.height.unwrap_or(1),
                            ],
                        )
                    })
                });
            if let Some((tex, dimensions)) = texture {
                let ratio = dimensions[0] as f32 / dimensions[1].max(1) as f32;
                let uv = Rect::from_center_size(
                    Pos2::new(0.5, 0.5),
                    Vec2::new((1. / ratio).min(1.), ratio.min(1.)),
                );
                p.image(tex, r, uv, white);
            } else {
                p.text(
                    r.left_top() + Vec2::splat(4.),
                    Align2::LEFT_TOP,
                    brief(&item.name, 14),
                    theme::font_medium(9.),
                    palette.text,
                );
            }
            if video {
                p.rect_filled(r, 0., Color32::from_black_alpha(40));
                square(&p, r, 22., Icon::Play, white);
                p.text(
                    r.right_bottom() - Vec2::splat(4.),
                    Align2::RIGHT_BOTTOM,
                    clock(item.media.duration_ms.unwrap_or_default(), false),
                    theme::font_medium(10.),
                    white,
                );
            }
        }
        if resp.hovered() {
            p.rect_stroke(
                r,
                0.,
                Stroke::new(1.5, palette.mint),
                egui::StrokeKind::Inside,
            );
        }
    }
    resp.on_hover_text(format!("Add {}", item.name)).clicked()
}

pub(crate) fn tray(ui: &mut egui::Ui, s: &mut EditorState) {
    let audio = s.add_tab == AddSubTab::Audio;
    let mut browser = std::mem::take(&mut s.media_browser);
    let list = items(s, &browser, audio);
    let palette = theme::palette();
    let width = ui.available_width().max(1.);
    let cols = if width >= 225. { 3 } else { 2 };
    let gap = if audio { 5. } else { 1. };
    let side = ((width - gap * (cols - 1) as f32) / cols as f32).clamp(42., 108.);
    let rows = (list.len() + 1).div_ceil(cols);
    let (area, _) =
        ui.allocate_exact_size(Vec2::new(width, rows as f32 * (side + gap)), Sense::hover());
    let at = |i: usize| {
        Rect::from_min_size(
            area.min + Vec2::new((i % cols) as f32, (i / cols) as f32) * (side + gap),
            Vec2::splat(side),
        )
    };
    let first = at(0);
    let all = Rect::from_min_max(
        first.min,
        Pos2::new(first.right(), first.top() + side * 0.57),
    );
    let files = Rect::from_min_max(all.left_bottom() + Vec2::Y * 2., first.max);
    for (r, label) in [(all, "View All"), (files, "Files")] {
        let resp = ui.interact(r, ui.make_persistent_id(label), Sense::click());
        let p = ui.painter_at(r);
        p.rect_filled(
            r,
            3.,
            if resp.hovered() {
                palette.surface_hover
            } else {
                palette.card
            },
        );
        if label == "View All" {
            for i in 0..6 {
                let pt = Pos2::new(
                    r.center().x + ((i % 3) as f32 - 1.) * 5.,
                    r.center().y - 9. + (i / 3) as f32 * 5.,
                );
                p.rect_filled(
                    Rect::from_center_size(pt, Vec2::splat(3.8)),
                    0.5,
                    palette.text,
                );
            }
        }
        p.text(
            r.center() + Vec2::Y * if label == "View All" { 8. } else { 0. },
            Align2::CENTER_CENTER,
            label,
            theme::font_medium(11.),
            if label == "Files" {
                palette.mint
            } else {
                palette.text
            },
        );
        if resp.clicked() {
            s.playing = false;
            if label == "Files" {
                browser.pick(ui.ctx(), audio)
            } else {
                browser.open(Some(if audio { Page::Audio } else { Page::Media }))
            }
        }
    }
    if list.is_empty() {
        let r = Rect::from_min_max(at(1).min, Pos2::new(area.right(), first.bottom()));
        let resp = ui.interact(r, ui.make_persistent_id("choose-media"), Sense::click());
        let p = ui.painter_at(r);
        p.rect_filled(
            r,
            4.,
            if resp.hovered() {
                palette.surface_hover
            } else {
                palette.surface
            },
        );
        square(
            &p,
            r.translate(Vec2::Y * (-13.)),
            18.,
            if audio { Icon::Music } else { Icon::Media },
            palette.mint,
        );
        p.text(
            r.center() + Vec2::Y * 6.,
            Align2::CENTER_CENTER,
            if audio { "Add audio" } else { "Add media" },
            theme::font_semibold(11.),
            palette.text,
        );
        p.text(
            r.center() + Vec2::Y * 20.,
            Align2::CENTER_CENTER,
            if audio {
                "M4A · MP3"
            } else {
                "Image · GIF · MP4"
            },
            theme::font_regular(9.),
            palette.text_muted,
        );
        if resp.clicked() {
            s.playing = false;
            browser.pick(ui.ctx(), audio)
        }
    }
    for (i, item) in list.iter().enumerate() {
        if card(ui, at(i + 1), s, item, &mut browser.posters) {
            add(ui.ctx(), s, &mut browser, item);
            break;
        }
    }
    if browser.picker.busy() {
        ui.label("Opening file manager…");
    }
    if let Some(e) = &browser.error {
        ui.colored_label(palette.danger, e);
    }
    s.media_browser = browser;
}

fn artist_row(
    ui: &mut egui::Ui,
    s: &EditorState,
    item: &Item,
    artist: &str,
    previewing: bool,
) -> (bool, bool) {
    let pal = theme::palette();
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 70.), Sense::hover());
    let cover = Rect::from_min_size(r.min, Vec2::splat(69.));
    let right = Rect::from_min_max(r.right_top() - Vec2::X * 52., r.max);
    let left = Rect::from_min_max(r.min, right.left_bottom());
    let play = ui.interact(
        left,
        ui.make_persistent_id(("preview", &item.media.id)),
        Sense::click(),
    );
    let import = ui.interact(
        right,
        ui.make_persistent_id(("insert", &item.media.id)),
        Sense::click(),
    );
    if ui.is_rect_visible(r) {
        let p = ui.painter_at(left);
        if play.hovered() {
            p.rect_filled(left, 0., pal.surface);
        }
        audio_art(&p, cover, item, s);
        square(
            &p,
            cover,
            21.,
            if previewing { Icon::Pause } else { Icon::Play },
            Color32::WHITE,
        );
        let x = cover.right() + 14.;
        let cap = ((left.right() - x) / 7.).max(5.) as usize;
        for (i, label) in [
            brief(&item.name, cap),
            brief(artist, cap + 2),
            clock(item.media.duration_ms.unwrap_or_default(), true),
        ]
        .into_iter()
        .enumerate()
        {
            p.text(
                Pos2::new(x, r.top() + 10. + i as f32 * 17.),
                Align2::LEFT_TOP,
                label,
                if i == 0 {
                    theme::font_medium(14.)
                } else {
                    theme::font_regular(12.)
                },
                if i == 0 { pal.text } else { pal.text_muted },
            );
        }
        plus(
            ui.painter(),
            right.center(),
            9.,
            if import.hovered() { pal.mint } else { pal.text },
        );
        ui.painter()
            .hline(r.x_range(), r.bottom(), Stroke::new(0.5, pal.border));
    }
    (
        play.on_hover_text("Preview").clicked(),
        import.on_hover_text("Add to timeline").clicked(),
    )
}

fn group_row(
    ui: &mut egui::Ui,
    s: &EditorState,
    label: &str,
    count: usize,
    icon: Icon,
    item: Option<&Item>,
) -> bool {
    let p = theme::palette();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 70.), Sense::click());
    if ui.is_rect_visible(r) {
        let cover = Rect::from_min_size(r.min, Vec2::splat(69.));
        if resp.hovered() {
            ui.painter().rect_filled(r, 0., p.surface);
        }
        if let Some(item) = item {
            audio_art(ui.painter(), cover, item, s);
        } else {
            square(ui.painter(), cover, 33., icon, p.text)
        }
        let x = cover.right() + 16.;
        let paint = ui.painter_at(Rect::from_min_max(cover.right_top(), r.max - Vec2::X * 30.));
        paint.text(
            Pos2::new(x, r.top() + 16.),
            Align2::LEFT_TOP,
            label,
            theme::font_medium(15.),
            p.text,
        );
        paint.text(
            Pos2::new(x, r.top() + 37.),
            Align2::LEFT_TOP,
            count.to_string(),
            theme::font_regular(12.),
            p.text,
        );
        ui.painter().text(
            r.right_center() - Vec2::X * 19.,
            Align2::CENTER_CENTER,
            "›",
            theme::font_regular(23.),
            p.text,
        );
        ui.painter()
            .hline(r.x_range(), r.bottom(), Stroke::new(0.5, p.border));
    }
    resp.clicked()
}

fn audio_library(
    ui: &mut egui::Ui,
    s: &mut EditorState,
    b: &mut Browser,
    page: &Page,
    list: &[Item],
) {
    b.tags
        .retain(|key, _| list.iter().any(|item| item.media.id == *key));
    for item in list {
        b.tags
            .entry(item.media.id.clone())
            .or_insert_with(|| Tags::read(&item.media));
    }
    let groups = |idx: usize| {
        let mut groups = BTreeMap::<String, (usize, &Item)>::new();
        for item in list {
            let name = &b.tags[&item.media.id].0[idx];
            groups.entry(name.clone()).or_insert((0, item)).0 += 1;
        }
        groups
    };
    match page {
        Page::Audio => {
            if group_row(ui, s, "Songs", list.len(), Icon::Music, None) {
                b.open(Some(Page::Songs));
                return;
            }
            for (i, icon) in [Icon::Template, Icon::Parent, Icon::Layers]
                .into_iter()
                .enumerate()
            {
                if group_row(ui, s, GROUPS[i], groups(i).len(), icon, None) {
                    b.open(Some(Page::Groups(i)));
                    return;
                }
            }
        }
        Page::Groups(i) => {
            for (name, (count, item)) in groups(*i) {
                if group_row(ui, s, &name, count, Icon::Music, Some(item)) {
                    b.open(Some(Page::Tracks(*i, name)));
                    return;
                }
            }
        }
        _ => {
            let query = b.query.trim().to_lowercase();
            let mut seen = 0;
            for item in list {
                let tags = &b.tags[&item.media.id].0;
                if let Page::Tracks(index, value) = page {
                    if &tags[*index] != value {
                        continue;
                    }
                }
                if !query.is_empty()
                    && !item.name.to_lowercase().contains(&query)
                    && !tags.iter().any(|v| v.to_lowercase().contains(&query))
                {
                    continue;
                }
                seen += 1;
                let previewing = b.audition.as_ref().is_some_and(|a| a.id == item.media.id);
                let (preview, insert) = artist_row(ui, s, item, &tags[1], previewing);
                if insert {
                    add(ui.ctx(), s, b, item);
                    return;
                }
                if preview {
                    b.audition = None;
                    if !previewing {
                        s.playing = false;
                        b.audition = Preview::new(item)
                    }
                }
            }
            if seen == 0 && !list.is_empty() {
                ui.label("No matching songs");
            }
        }
    }
}

pub(crate) fn overlay(ctx: &egui::Context, s: &mut EditorState) {
    let Some(page) = s.media_browser.page.clone() else {
        return;
    };
    let mut b = std::mem::take(&mut s.media_browser);
    let audio = page != Page::Media;
    let list = items(s, &b, audio);
    let p = theme::palette();
    let size = ctx.content_rect().size();
    let mobile = crate::mobile::stacked(size);
    let size = if mobile {
        size
    } else {
        (size - Vec2::splat(32.))
            .min(Vec2::new(580., 720.))
            .max(Vec2::new(220., 160.))
    };
    let modal = egui::Modal::new(egui::Id::unique("project-media-library"))
        .backdrop_color(p.scrim)
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .corner_radius(if mobile { 0 } else { 10 }),
        )
        .show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (header, _) = ui.allocate_exact_size(Vec2::new(size.x, 46.), Sense::hover());
            let left = Rect::from_min_size(header.min, Vec2::splat(46.));
            let right = Rect::from_min_max(header.right_top() - Vec2::X * 65., header.max);
            square(
                ui.painter(),
                left,
                18.,
                if page.back().is_some() {
                    Icon::Back
                } else {
                    Icon::Close
                },
                p.text,
            );
            ui.painter_at(Rect::from_min_max(left.right_top(), right.left_bottom()))
                .text(
                    header.center(),
                    Align2::CENTER_CENTER,
                    page.title(),
                    theme::font_medium(15.),
                    p.text,
                );
            ui.painter().text(
                right.center(),
                Align2::CENTER_CENTER,
                "Files",
                theme::font_semibold(13.),
                p.mint,
            );
            ui.painter()
                .hline(header.x_range(), header.bottom(), Stroke::new(1., p.border));
            if ui
                .interact(left, ui.make_persistent_id("back"), Sense::click())
                .clicked()
            {
                b.open(page.back());
                return;
            }
            if ui
                .interact(right, ui.make_persistent_id("files"), Sense::click())
                .clicked()
            {
                b.pick(ctx, audio)
            }
            if let Some(error) = &b.error {
                ui.colored_label(p.danger, error);
            }
            if !list.is_empty() && matches!(page, Page::Media | Page::Songs | Page::Tracks(..)) {
                egui::Frame::new().inner_margin(8).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut b.query)
                            .hint_text("Search")
                            .desired_width(ui.available_width())
                            .margin(egui::Margin::symmetric(8, 6)),
                    );
                });
            }
            egui::ScrollArea::vertical()
                .id_salt(("media-list", page.title()))
                .auto_shrink([false, false])
                .max_height(ui.available_height())
                .show(ui, |ui| {
                    if audio {
                        audio_library(ui, s, &mut b, &page, &list);
                    } else {
                        let width = ui.available_width();
                        let cols = if width > 420. { 4 } else { 3 };
                        let side = (width / cols as f32).max(1.);
                        let query = b.query.trim().to_lowercase();
                        let matches = list
                            .iter()
                            .filter(|item| item.name.to_lowercase().contains(&query))
                            .collect::<Vec<_>>();
                        let (area, _) = ui.allocate_exact_size(
                            Vec2::new(width, side * matches.len().div_ceil(cols) as f32),
                            Sense::hover(),
                        );
                        for (i, item) in matches.iter().enumerate() {
                            let r = Rect::from_min_size(
                                area.min + Vec2::new((i % cols) as f32, (i / cols) as f32) * side,
                                Vec2::splat(side - 1.),
                            );
                            if card(ui, r, s, item, &mut b.posters) {
                                add(ctx, s, &mut b, item);
                                return;
                            }
                        }
                        if !list.is_empty() && matches.is_empty() {
                            ui.label("No matching media");
                        }
                    }
                    if list.is_empty() {
                        ui.add_space(18.);
                        ui.vertical_centered(|ui| {
                            ui.label(if audio {
                                "No songs in this project"
                            } else {
                                "No photos or videos in this project"
                            });
                            ui.add_space(8.);
                            if ui
                                .add_sized([180., 38.], egui::Button::new("Browse files"))
                                .clicked()
                            {
                                b.pick(ctx, audio)
                            }
                        });
                    }
                });
        });
    if modal.should_close() {
        b.open(page.back())
    }
    s.media_browser = b;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gallery_picked_clips_are_opt_in_and_survive_same_project_remote_edits() {
        let ctx = egui::Context::default();
        let mut p = Preview::project();
        p.duration_frames = 3000;
        let mut s = EditorState::new(p, None);
        let clip = Asset::read(
            "Keep.mp4",
            include_bytes!("../server/tests/silent.mp4").to_vec(),
        )
        .unwrap();
        let first = Item::stage(Pick::Visual(clip.clone())).unwrap();
        let again = Item::stage(Pick::Visual(clip)).unwrap();
        let mut b = Browser::default();
        b.choose(&ctx, &mut s, Ok(Pick::Library(vec![first, again])));
        assert_eq!(b.page, Some(Page::Media));
        assert!(s.project.tracks.is_empty() && s.layers.is_empty() && s.project.media.is_empty());
        assert_eq!(items(&s, &b, false).len(), 1);
        b.open(None);
        s.media_browser = b;
        s.apply_shared(s.project.clone());
        let mut b = std::mem::take(&mut s.media_browser);
        let clip = items(&s, &b, false).pop().unwrap();
        add(&ctx, &mut s, &mut b, &clip);
        b.observe(&s);
        assert_eq!(s.project.media.len(), 1);
        assert_eq!(items(&s, &b, false).len(), 1);
        assert_eq!(s.layers[0].name, "Keep.mp4");
        s.undo();
        assert!(s.layers.is_empty());
        assert_eq!(items(&s, &b, false).len(), 1);
        assert!(items(&s, &b, true).is_empty());
    }
}
