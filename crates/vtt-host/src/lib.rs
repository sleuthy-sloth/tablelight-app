//! vtt-host — the GM host's Rust backend.
//!
//! What lives here: vault parsing/validation, the file watcher, the
//! content-addressed asset pipeline (blake3 ids, WebP pyramids, chunking),
//! and the append-only event log with snapshots.
//!
//! What never lives here: sockets. The webview on both ends already ships a
//! real WebRTC stack; the host hands event envelopes to the TS layer and
//! receives them back. One protocol implementation, not two.
//!
//! Modules:
//! - [`error`] — human-readable host errors
//! - [`vault`] — frontmatter splitting + definition parsing/validation
//! - [`journal`] — the append-only event log, replay, snapshots
//! - [`session`] — the single writer: journal + state, opened once
//! - [`watcher`] — external-edit detection → typed `VaultEvent`s

pub mod error;
pub mod journal;
pub mod session;
pub mod vault;
pub mod watcher;

pub use error::{HostError, Result};
pub use watcher::VaultEvent;

use std::path::Path;

/// What the watcher should do with a changed path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathClass {
    /// Human-owned Markdown — the campaign itself. Re-parse and validate.
    Definition,
    /// An image/audio asset. Re-hash; if the blake3 id changed, players
    /// re-fetch by hash.
    Asset,
    /// App-managed derivatives (WebP pyramids, fog masks, session logs).
    /// Watch-excluded: the app wrote these, and content-hash equality
    /// filters the resulting no-op events — this is what kills watcher loops.
    Derived,
    /// `.vtt/` runtime state. Never parsed as a definition.
    Runtime,
    /// `.obsidian/`, `.git/`, OS junk. Ignore entirely.
    Ignore,
}

/// Classify a vault-relative path.
///
/// Ordering matters: `.vtt` must be checked before the generic dot-rule
/// (it *is* a dot-directory), and `derived` only counts under `assets/`.
pub fn classify(path: &Path) -> PathClass {
    let mut derived = false;
    let mut prev_was_assets = false;

    for component in path.components() {
        let name = component.as_os_str().to_string_lossy();
        if name == ".vtt" {
            return PathClass::Runtime;
        }
        if name.starts_with('.') {
            return PathClass::Ignore;
        }
        if name == "derived" && prev_was_assets {
            derived = true;
        }
        prev_was_assets = name == "assets";
    }

    if derived {
        return PathClass::Derived;
    }

    match path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .as_deref()
    {
        Some("md") | Some("markdown") => PathClass::Definition,
        Some("png") | Some("jpg") | Some("jpeg") | Some("webp") | Some("gif")
        | Some("ogg") | Some("mp3") | Some("wav") | Some("flac") => PathClass::Asset,
        _ => PathClass::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn p(relative: &str) -> PathBuf {
        PathBuf::from("Yarrow-Hollow-Campaign").join(relative)
    }

    #[test]
    fn obsidian_and_git_are_ignored() {
        assert_eq!(classify(&p(".obsidian/workspace.json")), PathClass::Ignore);
        assert_eq!(classify(&p(".git/index")), PathClass::Ignore);
        assert_eq!(classify(&p(".DS_Store")), PathClass::Ignore);
    }

    #[test]
    fn runtime_state_beats_the_dot_rule() {
        assert_eq!(
            classify(&p(".vtt/session-2026-12-08.ndjson")),
            PathClass::Runtime
        );
    }

    #[test]
    fn markdown_anywhere_is_a_definition() {
        assert_eq!(classify(&p("Scenes/Yarrow Hollow.md")), PathClass::Definition);
        assert_eq!(classify(&p("Actors/NPCs/Goblin Sentry.md")), PathClass::Definition);
        assert_eq!(classify(&p("Journals/Arcane Colleges.md")), PathClass::Definition);
    }

    #[test]
    fn assets_hash_but_derived_is_excluded() {
        assert_eq!(classify(&p("assets/maps/yarrow-hollow.png")), PathClass::Asset);
        assert_eq!(classify(&p("assets/audio/forest-night.ogg")), PathClass::Asset);
        assert_eq!(classify(&p("assets/derived/yarrow-hollow.webp")), PathClass::Derived);
        assert_eq!(classify(&p("assets/derived/yarrow-hollow.fog.png")), PathClass::Derived);
        // a folder named "derived" outside assets is just a folder
        assert_eq!(classify(&p("notes/derived/thing.md")), PathClass::Definition);
    }

    #[test]
    fn unknown_formats_are_ignored() {
        assert_eq!(classify(&p("notes.pdf")), PathClass::Ignore);
        assert_eq!(classify(&p("Scenes/scratch.tmp")), PathClass::Ignore);
    }
}
