//! Durable originals for MCP. A client can reuse a receipt across launches,
//! but cannot choose a filesystem path or enumerate unrelated user files.
use super::*;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn directory() -> Result<PathBuf, String> {
    let root = projects_dir();
    let dir = root.join("Media");
    fs::create_dir_all(&root).map_err(|_| "Cannot create project library")?;
    for path in [&root, &dir] {
        if path == &dir {
            match fs::create_dir(path) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(_) => return Err("Cannot create Media directory".into()),
            }
        }
        if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err("Invalid media directory".into());
        }
    }
    Ok(dir)
}

fn key(bytes: &[u8], mime: &str) -> Result<String, String> {
    let (_, ext) = crate::archive::asset_type(mime).ok_or("Unknown media type")?;
    Ok(format!("{:x}.{ext}", Sha256::digest(bytes)))
}

pub(super) fn save(bytes: &[u8], mime: &str) -> Result<String, String> {
    let id = key(bytes, mime)?;
    let path = directory()?.join(&id);
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() == bytes.len() as u64 => {
            let mut digest = Sha256::new();
            let file = fs::File::open(&path).map_err(|_| "Cannot verify saved media")?;
            std::io::copy(&mut file.take(MAX as u64 + 1), &mut digest)
                .map_err(|_| "Cannot verify saved media")?;
            if !id.starts_with(&format!("{:x}.", digest.finalize())) {
                return Err("Stored media has changed".into());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            exoalight_shared::storage::atomic_write(&path, bytes)
                .map_err(|_| "Cannot save media. Check available space and storage permission.")?;
        }
        _ => return Err("Invalid saved media file".into()),
    }
    Ok(id)
}

pub(super) fn load(id: &str) -> Result<(&'static str, Vec<u8>), String> {
    let (hash, ext) = id.split_once('.').ok_or("Invalid asset_id")?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid asset_id".into());
    }
    let mime = TYPES
        .iter()
        .copied()
        .find(|m| {
            !m.starts_with("font/") && crate::archive::asset_type(m).is_some_and(|(_, e)| e == ext)
        })
        .ok_or("Invalid asset extension")?;
    let path = directory()?.join(id);
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX as u64)
    {
        return Err("Saved media missing or invalid".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "Cannot read saved asset")?;
    if bytes.len() > MAX || key(&bytes, mime)? != id {
        return Err("Stored media has changed".into());
    }
    Ok((mime, bytes))
}

// Only publish completed, recognized uploads. The editor validates full
// decodability when inserting the clip, under its normal memory budget.
pub(super) fn complete(u: &mut Upload) -> Result<Value, String> {
    let data = u.read()?;
    let has_audio = match u.mime.as_str() {
        "video/mp4" => crate::media::mp4::probe(&data)?.has_audio,
        "audio/mpeg" | "audio/mp4" => {
            u.file.rewind().map_err(|_| "Cannot probe audio")?;
            crate::audio::check_upload(
                u.file.try_clone().map_err(|_| "Cannot probe audio")?,
                &u.mime,
            )?;
            true
        }
        other => {
            let reader = image::ImageReader::new(std::io::Cursor::new(&data))
                .with_guessed_format()
                .map_err(|_| "Invalid image")?;
            if reader.format().is_none_or(|f| f.to_mime_type() != other) {
                return Err("Image does not match the supplied MIME type".into());
            }
            let (w, h) = reader
                .into_dimensions()
                .map_err(|_| "Invalid image dimensions")?;
            crate::media::validate_dimensions(w, h)?;
            false
        }
    };
    let id = save(&data, &u.mime)?;
    Ok(
        json!({"asset_id":id,"mime":u.mime,"has_audio":has_audio,"inserted":false,
        "next_step":match u.mime.as_str(){
            "video/mp4" if has_audio=>"Use media_layer_add for the video with sound, or audio_track_add for just its original AAC. Never add both at full volume.",
            "video/mp4"=>"This copy has no audio track. Check media_list and the original file before asking for separate audio.",
            _ if has_audio=>"Use audio_track_add with asset_id, project_id and frame. Verify playback with a temporary MP4.",
            _=>"Use media_layer_add with asset_id, project_id and frame."
        }}),
    )
}

// Capture legacy direct inserts and the actual M4A produced by extraction.
pub(in crate::server) fn receipt(p: &Project, id: &str) -> Result<Value, String> {
    let clip = p
        .tracks
        .iter()
        .find(|t| t.id == id)
        .and_then(|t| t.clips.first())
        .ok_or("Missing inserted clip")?;
    let m = p
        .media
        .iter()
        .find(|m| m.id == clip.media_id)
        .ok_or("Missing inserted media")?;
    let (mime, payload) = crate::archive::data_url(&m.uri).ok_or("Expected embedded media")?;
    let asset = save(&crate::media::raw(payload)?, mime)?;
    Ok(
        json!({"project_id":p.id,"layer_id":id,"media_id":m.id,"asset_id":asset,"mime":mime,
        "frame":clip.start_frame,"end_frame":clip.end_frame(),"has_audio":has_audio(p,m),
        "inserted":true,"next_step":"Verify the clip in media_list. Check sound and sync in a temporary MP4."}),
    )
}

pub(super) fn has_audio(p: &Project, m: &exoalight_shared::project::MediaRef) -> Option<bool> {
    use exoalight_shared::project::MediaKind;
    match m.kind {
        MediaKind::Audio => Some(true),
        MediaKind::Video => p
            .metadata
            .get(&format!("exoalign.video.audio.{}", m.id))
            .and_then(Value::as_bool)
            .or_else(|| {
                let data = crate::media::bytes(&m.uri).ok()?;
                crate::media::mp4::probe(&data).ok().map(|v| v.has_audio)
            }),
        _ => Some(false),
    }
}
