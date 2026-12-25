//! Settings live beside the library, independent of the active project.
use super::{theme::ThemeMode, MotionApp};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
pub(super) struct Settings {
    theme: ThemeMode,
    reduce_motion: bool,
    low_quality_preview: bool,
    default_duration: String,
    audio_resampling: String,
}

impl Settings {
    fn from_app(app: &MotionApp) -> Self {
        Self {
            theme: app.theme_mode,
            reduce_motion: app.feed.reduced,
            low_quality_preview: app.low_quality_preview,
            default_duration: app.default_duration.clone(),
            audio_resampling: app.audio_resampling.clone(),
        }
    }
    fn read(dir: &Path) -> io::Result<Self> {
        let path = dir.join("settings.json");
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() > 16384 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let value: Self = serde_json::from_slice(&fs::read(path)?)?;
        if !matches!(value.default_duration.as_str(), "1s" | "2s" | "3s" | "5s")
            || !matches!(value.audio_resampling.as_str(), "LOW" | "HIGH" | "ULTRA")
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(value)
    }
    fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&serde_json::to_vec_pretty(self)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(dir.join("settings.json"))?;
        Ok(())
    }
}

impl MotionApp {
    pub(super) fn load_preferences(&mut self) {
        match Settings::read(&crate::server::projects_dir()) {
            Ok(p) => {
                self.theme_mode = p.theme;
                self.feed.reduced = p.reduce_motion;
                self.low_quality_preview = p.low_quality_preview;
                self.default_duration = p.default_duration;
                self.audio_resampling = p.audio_resampling;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => self.status = format!("Cannot read settings. {e}"),
        }
        self.preferences = Some(Settings::from_app(self));
    }
    pub(super) fn persist_preferences(&mut self) {
        let Some(old) = &self.preferences else { return };
        if old.theme == self.theme_mode
            && old.reduce_motion == self.feed.reduced
            && old.low_quality_preview == self.low_quality_preview
            && old.default_duration == self.default_duration
            && old.audio_resampling == self.audio_resampling
        {
            return;
        }
        let next = Settings::from_app(self);
        if let Err(e) = next.save(&crate::server::projects_dir()) {
            self.status = format!("Cannot save settings. {e}");
        }
        self.preferences = Some(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_survive_reopen_and_invalid_data_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("exocore/ExoAlight");
        let mut app = MotionApp::default();
        for mode in [ThemeMode::Dark, ThemeMode::System, ThemeMode::Light] {
            app.theme_mode = mode;
            app.feed.reduced = true;
            let s = Settings::from_app(&app);
            s.save(&root).unwrap();
            assert!(Settings::read(&root).unwrap() == s);
        }
        fs::write(root.join("settings.json"), "{").unwrap();
        assert!(Settings::read(&root).is_err());
    }
}
