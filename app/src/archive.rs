//! Portable ExoAlight project documents. XML is self-contained for ordinary
//! saves. A ZIP carries the same typed tree, with shared binary assets stored
//! once each. Archive names are never used as local paths.
use base64::{engine::general_purpose::STANDARD, Engine};
use exoalight_shared::project::{MediaKind, Project};
use quick_xml::{
    events::{BytesStart, Event},
    Reader, XmlVersion,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use zip::{write::FileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub(crate) const MAX_XML: usize = 128 * 1024 * 1024;
const DOCUMENT: usize = 64 * 1024 * 1024;
const MAX_ASSETS: usize = 512;
const MAX_NODES: usize = 1_000_000;
const MAX_DEPTH: usize = 96;
const MANIFEST: &str = "project.xml";
pub(crate) const UNPACK: &str = "exoalign.archive.unpack";
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<exoalight version=\"1\">\n";
const TOO_BIG: &str = "Project exceeds the document or asset limit";

// The active bridge is still saved as pretty JSON, even for an XML library.
// Check that exact representation before replacing an existing XML document.
// Counting avoids allocating a second copy of every embedded media payload.
fn check_document_size(p: &Project, limit: usize) -> Result<(), String> {
    struct Budget(usize);
    impl Write for Budget {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self
                .0
                .checked_sub(bytes.len())
                .ok_or_else(|| std::io::Error::other(TOO_BIG))?;
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer_pretty(Budget(limit), p).map_err(message)
}

fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(crate) fn asset_type(mime: &str) -> Option<(&'static str, &'static str)> {
    Some(match mime {
        "image/png" => ("images", "png"),
        "image/jpeg" | "image/jpg" => ("images", "jpg"),
        "image/webp" => ("images", "webp"),
        "image/bmp" => ("images", "bmp"),
        "image/gif" => ("images", "gif"),
        "video/mp4" => ("videos", "mp4"),
        "video/webm" => ("videos", "webm"),
        "audio/mp4" | "audio/x-m4a" => ("audio", "m4a"),
        "audio/mpeg" => ("audio", "mp3"),
        "audio/wav" => ("audio", "wav"),
        "font/ttf" => ("fonts", "ttf"),
        "font/otf" => ("fonts", "otf"),
        _ => return None,
    })
}

pub(crate) fn data_url(s: &str) -> Option<(&str, &str)> {
    let (mime, payload) = s.strip_prefix("data:")?.split_once(";base64,")?;
    asset_type(mime)?;
    Some((mime, payload))
}

// Local legacy sessions may still remember old filenames. Never read those
// while packaging a project received from a different editor or the network.
fn media_url(url: &str, kind: MediaKind, importing: bool) -> Result<(), String> {
    if kind == MediaKind::Generated
        && (url.starts_with("builtin:") || url.starts_with("generated://"))
    {
        return Ok(());
    }
    let (mime, data) =
        data_url(url).ok_or("Import the source media files before sharing this project.")?;
    let matches = match kind {
        // Older documents used Video for both moving pictures and still images.
        MediaKind::Video => mime.starts_with("video/") || mime.starts_with("image/"),
        MediaKind::Image | MediaKind::Generated => mime.starts_with("image/"),
        MediaKind::Audio => mime.starts_with("audio/"),
    };
    if !matches || data.is_empty() || data.len() > crate::audio::LIMIT.div_ceil(3) * 4 {
        return Err("Missing, incompatible or oversized project media".into());
    }
    // ZIP encoding already decodes all outgoing assets. Check incoming inline
    // XML as a stream, so a malformed data URL cannot import as a blank layer.
    if importing {
        let mut decoder = base64::read::DecoderReader::new(data.as_bytes(), &STANDARD);
        let size = std::io::copy(&mut decoder, &mut std::io::sink())
            .map_err(|_| "Invalid embedded media encoding")?;
        if size == 0 || size > crate::audio::LIMIT as u64 {
            return Err("Empty or oversized project asset".into());
        }
    }
    Ok(())
}

fn portable(p: &Project, importing: bool) -> Result<(), String> {
    use crate::fonts;
    fn embedded(
        v: &Value,
        fonts: Option<&serde_json::Map<String, Value>>,
        importing: bool,
    ) -> Result<(), String> {
        match v {
            Value::Array(a) => {
                for child in a {
                    embedded(child, fonts, importing)?;
                }
            }
            Value::Object(o) => {
                for (k, child) in o {
                    match k.as_str() {
                        "source" | "fill_media_source" if !child.is_null() => {
                            let url = child.as_str().ok_or("Invalid layer source")?;
                            if !url.starts_with("builtin:") {
                                media_url(url, MediaKind::Video, importing)?;
                            }
                        }
                        "custom_font" if !child.is_null() => {
                            let name = child.as_str().ok_or("Invalid font reference")?;
                            if !fonts.is_some_and(|map| map.contains_key(name)) {
                                return Err(format!(
                                    "Missing custom font: {}",
                                    name.chars().take(80).collect::<String>()
                                ));
                            }
                        }
                        _ => embedded(child, fonts, importing)?,
                    }
                }
            }
            _ => (),
        }
        Ok(())
    }
    for item in &p.media {
        media_url(&item.uri, item.kind, importing)?;
    }
    let fonts = p
        .metadata
        .get("exoalign.fonts")
        .map(|v| v.as_object().ok_or("Invalid project font table"))
        .transpose()?;
    if let Some(map) = fonts {
        if map.len() > 32 {
            return Err("Project has too many custom fonts".into());
        }
        let mut total = 0;
        for (name, value) in map {
            let (_, payload) = value
                .as_str()
                .and_then(data_url)
                .filter(|(mime, _)| mime.starts_with("font/"))
                .ok_or("Missing embedded font")?;
            total += payload.len();
            if name.len() > 320
                || payload.len() > fonts::MAX.div_ceil(3) * 4
                || total > fonts::TOTAL.div_ceil(3) * 4
            {
                return Err("This project exceeds the custom font limit".into());
            }
            let bytes = STANDARD
                .decode(payload)
                .map_err(|_| "Invalid embedded font encoding")?;
            fonts::check(&bytes)?;
        }
    }
    for (key, value) in &p.metadata {
        if key != "exoalign.fonts" {
            embedded(value, fonts, importing)?;
        }
    }
    Ok(())
}

// Keep all original data types, even for unknown effects and custom metadata.
// XML attribute whitespace needs character references to survive normalization.
fn attribute(out: &mut String, key: &str, s: &str) {
    out.push(' ');
    out.push_str(key);
    if s.chars().any(
        |c| matches!(c,'\u{0}'..='\u{8}'|'\u{b}'|'\u{c}'|'\u{e}'..='\u{1f}'|'\u{fffe}'|'\u{ffff}'),
    ) {
        out.push_str("64=\"");
        STANDARD.encode_string(s.as_bytes(), out);
    } else {
        out.push_str("=\"");
        let esc = quick_xml::escape::escape(s);
        if esc.contains(['\n', '\r', '\t']) {
            out.push_str(
                &esc.replace('\n', "&#10;")
                    .replace('\r', "&#13;")
                    .replace('\t', "&#9;"),
            );
        } else {
            out.push_str(&esc);
        }
    }
    out.push('"');
}

fn item_tag(key: Option<&str>) -> &'static str {
    match key {
        Some("exoalign.editor.layers" | "children") => "layer",
        Some("tracks") => "track",
        Some("media") => "media",
        Some("effects") => "effect",
        Some("clips") => "clip",
        _ => "object",
    }
}

#[derive(Default)]
pub(crate) struct Package {
    pub xml: Vec<u8>,
    pub files: Vec<(String, Vec<u8>)>,
}

struct Encoder<'a> {
    out: String,
    files: Vec<(String, Vec<u8>)>,
    urls: HashMap<&'a str, usize>,
    external: bool,
    nodes: usize,
    size: usize,
}

impl<'a> Encoder<'a> {
    fn node(
        &mut self,
        v: &'a Value,
        key: Option<&str>,
        tag: &str,
        depth: usize,
    ) -> Result<(), String> {
        self.nodes += 1;
        if self.nodes > MAX_NODES || depth > MAX_DEPTH || self.out.len() > MAX_XML {
            return Err(TOO_BIG.into());
        }
        let asset = if self.external {
            v.as_str().and_then(data_url)
        } else {
            None
        };
        let name = match v {
            Value::Object(_) => tag,
            Value::Array(_) => "list",
            Value::String(_) if asset.is_some() => "asset",
            Value::String(_) => "string",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::Null => "null",
        };
        self.out.push('<');
        self.out.push_str(name);
        if let Some(k) = key {
            attribute(&mut self.out, "key", k)
        }
        match v {
            Value::Object(o) => {
                self.out.push_str(">\n");
                for (k, v) in o {
                    self.node(v, Some(k), "object", depth + 1)?
                }
            }
            Value::Array(a) => {
                self.out.push_str(">\n");
                for v in a {
                    self.node(v, None, item_tag(key), depth + 1)?
                }
            }
            _ => {
                match v {
                    Value::String(s) => {
                        if let Some((mime, payload)) = asset {
                            let index = if let Some(&i) = self.urls.get(s.as_str()) {
                                i
                            } else {
                                let i = self.files.len();
                                if i >= MAX_ASSETS || payload.len() > DOCUMENT {
                                    return Err(TOO_BIG.into());
                                }
                                let data = STANDARD
                                    .decode(payload)
                                    .map_err(|_| "Invalid embedded asset")?;
                                self.size = self.size.checked_add(data.len()).ok_or(TOO_BIG)?;
                                if data.is_empty() || self.size > DOCUMENT {
                                    return Err("Empty or oversized project asset".into());
                                }
                                let (dir, ext) = asset_type(mime).unwrap();
                                self.files.push((format!("{dir}/{:04}.{ext}", i + 1), data));
                                self.urls.insert(s, i);
                                i
                            };
                            attribute(&mut self.out, "path", &self.files[index].0);
                            attribute(&mut self.out, "mime", mime);
                        } else if s.starts_with("data:")
                            && data_url(s).is_some()
                            && s.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b":/;,+-=".contains(&b))
                        {
                            self.out.push_str(" value=\"");
                            self.out.push_str(s);
                            self.out.push('"');
                        } else {
                            attribute(&mut self.out, "value", s);
                        }
                    }
                    Value::Null => (),
                    _ => attribute(&mut self.out, "value", &v.to_string()),
                }
                self.out.push_str("/>\n");
                return Ok(());
            }
        }
        self.out.push_str("</");
        self.out.push_str(name);
        self.out.push_str(">\n");
        Ok(())
    }
}

// A normal XML uses the typefaces installed with the editor. For an
// independent ZIP keep the actual TTF of every face used in the timeline
// and presets alongside the user's own fonts, even inside nested groups.
fn text_face(layer: &serde_json::Map<String, Value>) -> Option<&'static str> {
    if layer.get("kind")?.as_str()? != "text"
        || layer.get("custom_font").is_some_and(|v| !v.is_null())
    {
        return None;
    }
    Some(
        match layer.get("text_style").and_then(|s| s["face"].as_str()) {
            Some("medium") => "Inter-Medium",
            Some("semi_bold") => "Inter-SemiBold",
            Some("bold") => "Inter-Bold",
            Some("extra_bold") => "Inter-ExtraBold",
            Some("mono") => "JetBrainsMono-Regular",
            Some("mono_semi_bold") => "JetBrainsMono-SemiBold",
            _ => "Inter-Regular",
        },
    )
}

fn add_typefaces(tree: &mut Value) {
    fn used(v: &Value, names: &mut HashSet<&'static str>) {
        match v {
            Value::Object(item) => {
                if let Some(name) = text_face(item) {
                    names.insert(name);
                }
                for child in item.values() {
                    used(child, names)
                }
            }
            Value::Array(items) => {
                for child in items {
                    used(child, names)
                }
            }
            _ => (),
        }
    }
    let mut names = HashSet::new();
    used(&tree["metadata"], &mut names);
    for (name, bytes) in crate::theme::TYPEFACES {
        if !names.contains(name) {
            continue;
        }
        let (family, license) = if name.starts_with("Inter-") {
            ("Inter", include_str!("../assets/fonts/LICENSE-INTER.txt"))
        } else {
            (
                "JetBrains Mono",
                include_str!("../assets/fonts/LICENSE-JETBRAINS-MONO.txt"),
            )
        };
        tree["typeface_licenses"][family] = Value::String(license.into());
        tree["typefaces"][name] =
            Value::String(format!("data:font/ttf;base64,{}", STANDARD.encode(bytes)));
    }
}

fn restore_typefaces(tree: &mut Value) -> Result<(), String> {
    fn rebind(value: &mut Value, face: &str, label: &str) {
        match value {
            Value::Object(item) => {
                if text_face(item) == Some(face) {
                    item.insert("custom_font".into(), label.into());
                }
                for child in item.values_mut() {
                    rebind(child, face, label)
                }
            }
            Value::Array(items) => {
                for child in items {
                    rebind(child, face, label)
                }
            }
            _ => (),
        }
    }
    let Some(root) = tree.as_object_mut() else {
        return Err("Missing project object".into());
    };
    root.remove("typeface_licenses");
    let Some(Value::Object(fonts)) = root.remove("typefaces") else {
        return Ok(());
    };
    for (face, data) in fonts {
        let Some((_, local)) = crate::theme::TYPEFACES
            .iter()
            .find(|(name, _)| *name == face)
        else {
            return Err("Unknown bundled typeface".into());
        };
        let payload = data
            .as_str()
            .and_then(|s| s.strip_prefix("data:font/ttf;base64,"))
            .filter(|s| s.len() <= crate::fonts::MAX.div_ceil(3) * 4)
            .ok_or("Invalid archived typeface")?;
        let bytes = STANDARD
            .decode(payload)
            .map_err(|_| "Invalid typeface data")?;
        if bytes == *local {
            continue;
        }
        // Keep the original design if this editor ships a newer font file.
        crate::fonts::check(&bytes)?;
        let metadata = &mut tree["metadata"];
        if !metadata.is_object()
            || !(metadata["exoalign.fonts"].is_null() || metadata["exoalign.fonts"].is_object())
        {
            return Err("Invalid archived fonts".into());
        }
        let label = (1..=33)
            .map(|n| format!("{face} (archive {n})"))
            .find(|key| metadata["exoalign.fonts"].get(key).is_none())
            .ok_or("Too many fonts")?;
        rebind(metadata, &face, &label);
        metadata["exoalign.fonts"][&label] = data;
    }
    Ok(())
}

pub(crate) fn package(p: &Project, external: bool) -> Result<Package, String> {
    p.validate()
        .map_err(|e| format!("Invalid project: {e:?}"))?;
    check_document_size(p, DOCUMENT)?;
    if external {
        portable(p, false)?
    }
    let mut tree = serde_json::to_value(p).map_err(message)?;
    if external {
        add_typefaces(&mut tree);
    }
    let mut writer = Encoder {
        out: HEADER.into(),
        files: Vec::new(),
        urls: HashMap::new(),
        external,
        nodes: 0,
        size: 0,
    };
    writer.node(&tree, None, "project", 0)?;
    writer.out.push_str("</exoalight>\n");
    if writer.out.len() + writer.size > MAX_XML {
        return Err(TOO_BIG.into());
    }
    Ok(Package {
        xml: writer.out.into_bytes(),
        files: writer.files,
    })
}

pub(crate) fn xml(p: &Project) -> Result<Vec<u8>, String> {
    package(p, false).map(|doc| doc.xml)
}

pub(crate) fn zip(p: &Project) -> Result<Vec<u8>, String> {
    let mut bytes = Cursor::new(Vec::new());
    write_zip(p, &mut bytes)?;
    Ok(bytes.into_inner())
}

pub(crate) fn write_zip(
    p: &Project,
    writer: &mut (impl Write + std::io::Seek),
) -> Result<u64, String> {
    let doc = package(p, true)?;
    let mut zip = ZipWriter::new(writer);
    let options = FileOptions::default().unix_permissions(0o600);
    zip.start_file(
        MANIFEST,
        options.compression_method(CompressionMethod::Deflated),
    )
    .map_err(message)?;
    zip.write_all(&doc.xml).map_err(message)?;
    for (path, bytes) in doc.files {
        zip.start_file(path, options.compression_method(CompressionMethod::Stored))
            .map_err(message)?;
        zip.write_all(&bytes).map_err(message)?;
    }
    let size = zip
        .finish()
        .map_err(message)?
        .stream_position()
        .map_err(message)?;
    if size > DOCUMENT as u64 {
        return Err(TOO_BIG.into());
    }
    Ok(size)
}

#[derive(Default)]
struct Attrs {
    key: Option<String>,
    value: Option<String>,
    path: Option<String>,
    mime: Option<String>,
}
fn attrs(tag: &BytesStart<'_>, r: &Reader<&[u8]>) -> Result<Attrs, String> {
    let mut fields = Attrs::default();
    for a in tag.attributes() {
        let a = a.map_err(message)?;
        let name = a.key.as_ref();
        let target = match name {
            b"key" | b"key64" => &mut fields.key,
            b"value" | b"value64" => &mut fields.value,
            b"path" => &mut fields.path,
            b"mime" => &mut fields.mime,
            _ => return Err("Unknown ExoAlight XML attribute".into()),
        };
        if target.is_some() {
            return Err("Duplicate ExoAlight XML attribute".into());
        }
        let v = a
            .decoded_and_normalized_value(XmlVersion::Explicit1_0, r.decoder())
            .map_err(message)?;
        *target = Some(if name.ends_with(b"64") {
            String::from_utf8(STANDARD.decode(v.as_bytes()).map_err(message)?).map_err(message)?
        } else {
            v.into_owned()
        });
    }
    Ok(fields)
}

#[derive(Default)]
struct Assets {
    files: HashMap<String, Vec<u8>>,
    used: HashSet<String>,
    expanded: usize,
    nodes: usize,
}
impl Assets {
    fn charge(&mut self, len: usize) -> Result<(), String> {
        self.expanded = self.expanded.checked_add(len).ok_or(TOO_BIG)?;
        if self.expanded > DOCUMENT {
            return Err(TOO_BIG.into());
        }
        Ok(())
    }
    fn scalar(&mut self, tag: &[u8], a: Attrs) -> Result<Value, String> {
        if tag == b"asset" && a.value.is_none() {
            let path = a.path.ok_or("Missing asset path")?;
            let mime = a.mime.ok_or("Missing asset type")?;
            let (dir, ext) = asset_type(&mime).ok_or("Unsupported asset type")?;
            if !path.starts_with(&format!("{dir}/")) || !path.ends_with(&format!(".{ext}")) {
                return Err("Asset path does not match its type".into());
            }
            let len = self.files.get(&path).ok_or("Missing asset in ZIP")?.len();
            self.charge(len.div_ceil(3) * 4 + mime.len() + 13)?;
            let mut url = format!("data:{mime};base64,");
            STANDARD.encode_string(&self.files[&path], &mut url);
            self.used.insert(path);
            return Ok(Value::String(url));
        }
        if a.path.is_some() || a.mime.is_some() {
            return Err("Unexpected asset attributes".into());
        }
        if tag == b"null" && a.value.is_none() {
            return Ok(Value::Null);
        }
        let value = a.value.ok_or("Missing project property")?;
        self.charge(value.len())?;
        match tag {
            b"string" => Ok(Value::String(value)),
            b"bool" => value.parse::<bool>().map(Value::Bool).map_err(message),
            b"number" => value
                .parse::<serde_json::Number>()
                .map(Value::Number)
                .map_err(message),
            _ => Err("Unexpected project property".into()),
        }
    }
    fn children(
        &mut self,
        r: &mut Reader<&[u8]>,
        depth: usize,
        list: bool,
    ) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err("Project is nested too deeply".into());
        }
        let mut out = if list {
            Value::Array(Vec::new())
        } else {
            Value::Object(Default::default())
        };
        loop {
            let (node, empty) = match event(r)? {
                Event::End(_) => break,
                Event::Start(node) => (node, false),
                Event::Empty(node) => (node, true),
                _ => return Err("Invalid project XML".into()),
            };
            self.nodes += 1;
            if self.nodes > MAX_NODES {
                return Err(TOO_BIG.into());
            }
            let mut args = attrs(&node, r)?;
            let key = args.key.take();
            if let Some(k) = key.as_ref() {
                self.charge(k.len())?
            }
            let name = node.name();
            let v = if empty {
                self.scalar(name.as_ref(), args)?
            } else {
                if args.value.is_some() || args.mime.is_some() || args.path.is_some() {
                    return Err("Invalid group attributes".into());
                }
                let is_list = match name.as_ref() {
                    b"list" => true,
                    b"layer" | b"media" | b"track" | b"clip" | b"effect" | b"object" => false,
                    _ => return Err("Unknown element in project XML".into()),
                };
                self.children(r, depth + 1, is_list)?
            };
            match (&mut out, key) {
                (Value::Array(a), None) => a.push(v),
                (Value::Object(o), Some(k)) if !o.contains_key(&k) => {
                    o.insert(k, v);
                }
                _ => return Err("Duplicate or invalid project property".into()),
            }
        }
        Ok(out)
    }
}

fn event<'a>(r: &mut Reader<&'a [u8]>) -> Result<Event<'a>, String> {
    loop {
        match r.read_event().map_err(message)? {
            Event::Text(t) if t.as_ref().iter().all(u8::is_ascii_whitespace) => (),
            Event::Comment(_) => (),
            e => return Ok(e),
        }
    }
}

fn parse(xml: &[u8], mut assets: Assets) -> Result<Project, String> {
    if xml.len() > MAX_XML {
        return Err(TOO_BIG.into());
    }
    let mut r = Reader::from_reader(xml);
    let mut root = event(&mut r)?;
    if matches!(root, Event::Decl(_)) {
        root = event(&mut r)?
    }
    let Event::Start(root) = root else {
        return Err("Missing ExoAlight XML header".into());
    };
    let version = root.try_get_attribute("version").map_err(message)?;
    if root.name().as_ref() != b"exoalight" || !version.is_some_and(|v| v.value.as_ref() == b"1") {
        return Err("Unsupported ExoAlight XML version".into());
    }
    if !matches!(event(&mut r)?,Event::Start(tag) if tag.name().as_ref()==b"project") {
        return Err("Missing project in XML".into());
    }
    let mut value = assets.children(&mut r, 0, false)?;
    if !matches!(event(&mut r)?, Event::End(_))
        || !matches!(event(&mut r)?, Event::Eof)
        || assets.used.len() != assets.files.len()
    {
        return Err("Unexpected project data or unused ZIP entries".into());
    }
    drop(assets);
    if value.get("typefaces").is_some() {
        restore_typefaces(&mut value)?;
    }
    let p: Project = serde_json::from_value(value).map_err(message)?;
    p.validate()
        .map_err(|e| format!("Invalid project: {e:?}"))?;
    Ok(p)
}

pub(super) fn local_xml(data: &[u8]) -> Result<Project, String> {
    parse(data, Assets::default())
}

// Restrict input to the ordinary single-disk format used by the writer. Bound
// directory entries *before* ZipArchive can reserve memory from their count.
fn unzip(data: &[u8]) -> Result<Project, String> {
    if data.len() > DOCUMENT || data.len() < 22 {
        return Err("Invalid ZIP size".into());
    }
    let end = data.len() - 22;
    let footer = &data[end..];
    let count = u16::from_le_bytes([footer[10], footer[11]]) as usize;
    let directory = u32::from_le_bytes(footer[16..20].try_into().unwrap()) as usize;
    let len = u32::from_le_bytes(footer[12..16].try_into().unwrap()) as usize;
    if footer[..8] != *b"PK\x05\x06\0\0\0\0"
        || footer[8..10] != footer[10..12]
        || footer[20..] != [0, 0]
        || !(1..=MAX_ASSETS + 1).contains(&count)
        || directory.checked_add(len) != Some(end)
        || end >= 20 && &data[end - 20..end - 16] == b"PK\x06\x07"
    {
        return Err("Expected a single ExoAlight project ZIP".into());
    }
    let mut z = ZipArchive::new(Cursor::new(data)).map_err(message)?;
    if z.len() != count {
        return Err("Invalid ZIP directory".into());
    }
    let mut size = 0;
    let mut assets = Assets::default();
    let mut manifest = None;
    for i in 0..count {
        let f = z.by_index(i).map_err(message)?;
        let name = f.name().to_owned();
        if f.enclosed_name().is_none()
            || name.contains(['\\', ':'])
            || name.len() > 100
            || f.is_dir()
            || f.unix_mode()
                .is_some_and(|m| !matches!(m & 0o170000, 0 | 0o100000))
            || !matches!(
                f.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
        {
            return Err("Invalid ZIP entry".into());
        }
        if name != MANIFEST {
            let (dir, file) = name.split_once('/').ok_or("Unexpected ZIP entry")?;
            if !matches!(dir, "audio" | "images" | "videos" | "fonts")
                || file.starts_with('.')
                || !file
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return Err("Invalid asset name".into());
            }
        }
        let n = usize::try_from(f.size()).map_err(message)?;
        size = usize::checked_add(size, n).ok_or(TOO_BIG)?;
        if n == 0 || size > MAX_XML || name != MANIFEST && n > DOCUMENT {
            return Err("Empty or oversized ZIP entry".into());
        }
        let mut bytes = Vec::new();
        f.take(n as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(message)?;
        if bytes.len() != n {
            return Err("ZIP size mismatch".into());
        }
        let old = if name == MANIFEST {
            manifest.replace(bytes)
        } else {
            assets.files.insert(name, bytes)
        };
        if old.is_some() {
            return Err("Duplicate file in project ZIP".into());
        }
    }
    parse(&manifest.ok_or("Project ZIP needs project.xml")?, assets)
}

/// Native project picker. Local library XML and MCP documents use their
/// own loaders, so a renamed standalone document cannot enter via Upload.
pub(crate) fn read_upload(path: &std::path::Path) -> Result<Project, String> {
    const EXPECTED: &str = "Choose an ExoAlight project ZIP (.zip)";
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err(EXPECTED.into());
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .map_err(message)?
        .take(DOCUMENT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(message)?;
    if !data.starts_with(b"PK\x03\x04") {
        return Err(EXPECTED.into());
    }
    let mut project = read(&data)?;
    project.metadata.insert(UNPACK.into(), true.into());
    Ok(project)
}

pub(crate) fn read(data: &[u8]) -> Result<Project, String> {
    let p = if data.starts_with(b"PK\x03\x04") {
        unzip(data)
    } else {
        parse(data, Assets::default())
    }?;
    check_document_size(&p, DOCUMENT)?;
    portable(&p, true)?;
    if let Some(layers) = p.metadata.get("exoalign.editor.layers") {
        <Vec<crate::state::Layer> as serde::Deserialize>::deserialize(layers)
            .map_err(|e| format!("Invalid layer in project: {e}"))?;
    }
    Ok(p)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{Layer, LayerKind};
    use eframe::egui::Color32;
    use exoalight_shared::project::{FrameRate, MediaRef};
    use serde_json::json;

    pub(crate) fn example() -> Project {
        let mut p = Project::new(
            "old-id",
            "/../우리 <new> & “日本” \n'\"⭐",
            720,
            1280,
            FrameRate {
                numerator: 30000,
                denominator: 1001,
            },
        );
        p.duration_frames = 610;
        for (id, kind, mime) in [
            ("v", MediaKind::Video, "video/mp4"),
            ("a", MediaKind::Audio, "audio/mp4"),
            ("i", MediaKind::Image, "image/png"),
        ] {
            p.media.push(MediaRef {
                id: id.into(),
                uri: format!("data:{mime};base64,{}", STANDARD.encode(id)).into(),
                kind,
                duration_ms: None,
                width: None,
                height: None,
                checksum_sha256: None,
            });
        }
        let font = STANDARD.encode(include_bytes!("../assets/fonts/Lora-Variable.ttf"));
        p.metadata.insert(
            "exoalign.fonts".into(),
            json!({"Title & 2":format!("data:font/ttf;base64,{font}")}),
        );
        p.metadata.insert(
            "test\t<&\r\n".into(),
            json!([null, 1.25, -0.0, u64::MAX, false, "\r\n\t\u{1}"]),
        );
        let mut group = Layer::new(
            "Contains media".into(),
            LayerKind::Group,
            "group",
            Color32::WHITE,
            0.,
            3.,
        );
        let mut child = Layer::new(
            "Image".into(),
            LayerKind::Media,
            "image",
            Color32::WHITE,
            0.,
            3.,
        );
        child.source = Some(p.media[2].uri.clone());
        group.children.push(child);
        let mut text = Layer::new(
            "Title".into(),
            LayerKind::Text,
            "Text",
            Color32::WHITE,
            0.,
            3.,
        );
        text.custom_font = Some("Title & 2".into());
        group.children.push(text);
        p.metadata
            .insert("exoalign.editor.layers".into(), json!([group]));
        p
    }
    #[test]
    fn archive_only_copies_used_bundled_typefaces_and_keeps_custom_fonts() {
        let mut p = example();
        let mut title = Layer::new(
            "Subhead".into(),
            LayerKind::Text,
            "Text",
            Color32::WHITE,
            0.,
            2.,
        );
        title.text_style.face = crate::text_tool::Face::ExtraBold;
        p.metadata.get_mut("exoalign.editor.layers").unwrap()[0]["children"]
            .as_array_mut()
            .unwrap()
            .push(json!(title));
        let pack = package(&p, true).unwrap();
        assert_eq!(
            pack.files
                .iter()
                .filter(|(name, _)| name.starts_with("fonts/"))
                .count(),
            2
        );
        assert!(pack
            .files
            .iter()
            .any(|(_, b)| b.as_slice() == include_bytes!("../assets/fonts/Inter-ExtraBold.ttf")));
        assert!(String::from_utf8(pack.xml)
            .unwrap()
            .contains("Inter-ExtraBold"));
        assert_eq!(read(&zip(&p).unwrap()).unwrap(), p);
        // Standalone XML stays compact and still embeds the custom typeface.
        let xml = xml(&p).unwrap();
        assert_eq!(read(&xml).unwrap(), p);
        assert!(!String::from_utf8(xml)
            .unwrap()
            .contains("typeface_licenses"));
    }

    #[test]
    fn upload_requires_project_zip_and_preserves_assets() {
        let dir = tempfile::tempdir().unwrap();
        let project = example();
        let data = zip(&project).unwrap();
        let path = dir.path().join("Motion.ZIP");
        std::fs::write(&path, &data).unwrap();
        let mut imported = read_upload(&path).unwrap();
        assert_eq!(imported.metadata.remove(UNPACK), Some(Value::Bool(true)));
        assert_eq!(imported, project);
        for ext in ["xml", "json", "exoalign", ""] {
            let other = path.with_extension(ext);
            std::fs::write(&other, &data).unwrap();
            assert!(read_upload(&other).is_err());
        }
        for invalid in [
            xml(&project).unwrap(),
            serde_json::to_vec(&project).unwrap(),
            b"PK\x03\x04".to_vec(),
        ] {
            std::fs::write(&path, invalid).unwrap();
            assert!(read_upload(&path).is_err());
        }
    }

    #[test]
    fn archive_layer_asset_and_font_roundtrip() {
        let p = example();
        let standalone = xml(&p).unwrap();
        assert_eq!(read(&standalone).unwrap(), p);
        let data = zip(&p).unwrap();
        assert_eq!(read(&data).unwrap(), p);
        let mut z = ZipArchive::new(Cursor::new(&data)).unwrap();
        assert_eq!(z.len(), 5);
        let mut text = String::new();
        z.by_name(MANIFEST)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(text.contains("<layer>") && text.contains("videos/") && text.contains("fonts/"));
        assert!(!text.contains(";base64,"));
        assert_eq!(text.matches("images/").count(), 2);
        let mut font = Vec::new();
        let name = z
            .file_names()
            .find(|name| name.starts_with("fonts/"))
            .unwrap()
            .to_owned();
        z.by_name(&name).unwrap().read_to_end(&mut font).unwrap();
        assert_eq!(
            font.as_slice(),
            include_bytes!("../assets/fonts/Lora-Variable.ttf")
        );
    }
    #[test]
    fn archive_budget_matches_the_active_document_format() {
        let p = example();
        let bytes = serde_json::to_vec_pretty(&p).unwrap();
        assert!(check_document_size(&p, bytes.len()).is_ok());
        assert!(check_document_size(&p, bytes.len() - 1).is_err());
    }
    #[test]
    fn archive_missing_referenced_font_or_invalid_inline_asset_is_reported() {
        let mut p = example();
        let fonts = p.metadata.remove("exoalign.fonts").unwrap();
        assert!(zip(&p).unwrap_err().contains("Title & 2"));
        // Keep ordinary local saves recoverable even for damaged older documents.
        let saved = xml(&p).unwrap();
        assert_eq!(parse(&saved, Assets::default()).unwrap(), p);
        assert!(read(&saved).unwrap_err().contains("Title & 2"));
        p.metadata.insert("exoalign.fonts".into(), fonts);
        p.media[0].uri = "data:video/mp4;base64,%%%%".into();
        assert!(read(&xml(&p).unwrap()).is_err());
        p.media[0].uri = "data:video/mp4;base64,".into();
        assert!(read(&xml(&p).unwrap()).is_err());
        p.media.remove(0);
        p.metadata.get_mut("exoalign.fonts").unwrap()["Title & 2"] =
            json!("data:font/ttf;base64,Zm9udA==");
        assert!(zip(&p).is_err());
    }
    #[test]
    fn archive_embedded_legacy_stills_and_builtin_sources_roundtrip() {
        let mut p = example();
        p.media[0].uri = p.media[2].uri.clone();
        p.media[2].kind = MediaKind::Generated;
        assert_eq!(read(&zip(&p).unwrap()).unwrap(), p);
        p.media[2].uri = "builtin:Cyber Grid".into();
        assert_eq!(read(&zip(&p).unwrap()).unwrap(), p);
        p.media[2].uri = "/not/a/project/asset".into();
        assert!(zip(&p).is_err());
    }
    fn raw_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, b) in files {
            writer.start_file(*name, FileOptions::default()).unwrap();
            writer.write_all(b).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }
    #[test]
    fn archive_rejects_unsafe_or_incomplete_input() {
        let mut p = example();
        let document = package(&p, true).unwrap().xml;
        for name in [
            "../escape",
            "/root",
            "images/../file.png",
            "images/b\\c.png",
            "fonts/a:b.ttf",
            "images/a.png",
            "project.xml",
        ] {
            assert!(read(&raw_zip(&[(MANIFEST, &document), (name, b"unexpected")])).is_err());
        }
        assert!(read(&raw_zip(&[(MANIFEST, &document)])).is_err());
        assert!(read(b"<!DOCTYPE exoalight><exoalight version=\"1\"></exoalight>").is_err());
        let mut b = zip(&p).unwrap();
        let n = b.len();
        b[n - 12..n - 10].copy_from_slice(&65535u16.to_le_bytes());
        assert!(read(&b).is_err());
        p.media[0].uri = "/etc/invalid".into();
        assert!(zip(&p).is_err());
        assert!(read(&xml(&p).unwrap()).is_err());
    }

    #[test]
    fn archive_real_project_when_supplied() {
        let Some(path) = std::env::var_os("EXOALIGHT_ARCHIVE_FIXTURE") else {
            return;
        };
        let p: Project = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let start = std::time::Instant::now();
        let document = xml(&p).unwrap();
        let encoded = start.elapsed();
        assert_eq!(read(&document).unwrap(), p);
        let parsed = start.elapsed() - encoded;
        let bytes = zip(&p).unwrap();
        assert_eq!(read(&bytes).unwrap(), p);
        eprintln!(
            "XML {} bytes (save {:?}, read {:?}), ZIP {} bytes",
            document.len(),
            encoded,
            parsed,
            bytes.len()
        );
    }
}
