//! Rust home for shared ExoAlight editor and media functionality.
//!
//! Modules are migrated from `../../shared/` in small, behavior-preserving batches.
//! The reference implementation remains authoritative until each batch is
//! recorded as migrated in `../../docs-updates-code/`.

pub mod audio;
pub mod compositor;
pub mod easing;
pub mod effects;
pub mod export_name;
pub mod history;
pub mod legacy_project;
pub mod legacy_xml;
pub mod project;
pub mod recommendations;
pub mod render;
pub mod storage;
pub mod text_time;
pub mod timeline;

pub use project::{
    Clip, Effect, FrameRate, MediaKind, MediaRef, Project, ProjectError, Rational, Track, TrackKind,
};
