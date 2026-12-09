//! The vault watcher: external edits (Obsidian, VS Code, anything) become
//! typed `VaultEvent`s through the path classifier and a content-hash
//! no-op filter.
//!
//! The hash filter is what kills watcher loops: the app's own writes land
//! in classified paths with identical bytes, hash equal to the cache, and
//! produce no event.

use crate::vault::parse_definition;
use crate::{classify, PathClass};
use blake3::Hasher;
use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use vtt_core::defs::Definition;

#[derive(Debug, Clone, PartialEq)]
pub enum VaultEvent {
    /// A parsed, validated definition changed. Renderer + UI refresh.
    DefinitionUpdated { path: PathBuf, definition: Definition },
    /// A definition file exists but does not parse (half-typed YAML in
    /// Obsidian). The UI lists it as "needs attention" with the file name
    /// and the fault — it never blanks the scene (D6).
    DefinitionInvalid { path: PathBuf, why: String },
    /// The definition file is gone. The index drops it on the next
    /// refresh; its historical journal events stay inert, not broken.
    DefinitionRemoved { path: PathBuf },
    /// An asset's content changed; `hash` is its new blake3 id — players
    /// fetch by hash, so this alone is the whole asset sync story.
    AssetChanged { path: PathBuf, hash: String },
}

type ContentCache = Arc<Mutex<HashMap<PathBuf, String>>>;

pub struct VaultWatcher {
    events: mpsc::Receiver<VaultEvent>,
    cache: ContentCache,
    /// Holds the OS watcher; dropping it unsubscribes.
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

impl VaultWatcher {
    /// Watch a vault root recursively. Debounced 300 ms — Obsidian saves
    /// in a burst, and one batch beats three reloads.
    pub fn start(root: &Path) -> crate::Result<Self> {
        let (tx, events) = mpsc::channel();
        let cache: ContentCache = Arc::new(Mutex::new(HashMap::new()));
        let root = root.to_path_buf();
        let cb_cache = Arc::clone(&cache);
        let cb_root = root.clone();

        let mut debouncer = new_debouncer(
            Duration::from_millis(300),
            None,
            move |res: DebounceEventResult| {
            let Ok(batches) = res else { return };
            let mut out = Vec::new();
            if let Ok(mut cache) = cb_cache.lock() {
                for batch in &batches {
                    for path in &batch.event.paths {
                        process_path(&cb_root, path, &mut cache, &mut out);
                    }
                }
            }
            for event in out {
                let _ = tx.send(event); // receiver gone = shutting down
            }
        })?;

        debouncer.watch(&root, RecursiveMode::Recursive)?;

        Ok(Self { events, cache, _debouncer: debouncer })
    }

    pub fn events(&self) -> &mpsc::Receiver<VaultEvent> {
        &self.events
    }

    /// Content hashes seen so far (path → blake3), for tests and `vtt doctor`.
    pub fn cache(&self) -> &ContentCache {
        &self.cache
    }
}

/// Route one fs path. Split from the debouncer callback so it is testable
/// without an OS file-watch event — the callback is a thin loop over this.
fn process_path(
    root: &Path,
    path: &Path,
    cache: &mut HashMap<PathBuf, String>,
    out: &mut Vec<VaultEvent>,
) {
    let Ok(rel) = path.strip_prefix(root) else { return };
    match classify(rel) {
        PathClass::Definition => {
            let text = match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    // deleted (or moved): forget its hash so a recreated
                    // file at the same path emits again
                    cache.remove(rel);
                    out.push(VaultEvent::DefinitionRemoved {
                        path: rel.to_path_buf(),
                    });
                    return;
                }
                // transient IO error (sync lag, permission race): the next
                // event for the path retries
                Err(_) => return,
            };
            let hash = hash_of(text.as_bytes());
            if cache.get(rel) == Some(&hash) {
                return; // no-op write (including the app's own)
            }
            cache.insert(rel.to_path_buf(), hash);
            match parse_definition(&text, &rel.to_string_lossy()) {
                Ok(definition) => out.push(VaultEvent::DefinitionUpdated {
                    path: rel.to_path_buf(),
                    definition,
                }),
                // A half-saved or hand-broken file is reported, not a
                // crash: the UI shows the file and the fault, and the next
                // save retries (D6).
                Err(e) => out.push(VaultEvent::DefinitionInvalid {
                    path: rel.to_path_buf(),
                    why: e.to_string(),
                }),
            }
        }
        PathClass::Asset => {
            let Ok(bytes) = std::fs::read(path) else { return };
            let hash = hash_of(&bytes);
            if cache.get(rel) == Some(&hash) {
                return;
            }
            cache.insert(rel.to_path_buf(), hash.clone());
            out.push(VaultEvent::AssetChanged { path: rel.to_path_buf(), hash });
        }
        // Derived/Runtime/Ignore: the app's own outputs and junk.
        _ => {}
    }
}

fn hash_of(bytes: &[u8]) -> String {
    let mut hasher = Hasher::new();
    hasher.update(bytes);
    hasher.finalize().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    const SCENE: &str = "---\ntype: scene\nid: yarrow\nschema: 1\nname: Yarrow Hollow\nmap: m.webp\n---\nbody\n";

    fn rel(root: &Path, rel: &str) -> (PathBuf, PathBuf) {
        let full = root.join(rel);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        (root.to_path_buf(), full)
    }

    #[test]
    fn definitions_route_dedupe_and_reparse() {
        let dir = TempDir::new().unwrap();
        let (root, file) = rel(dir.path(), "Scenes/Yarrow.md");
        fs::write(&file, SCENE).unwrap();

        let mut cache = HashMap::new();
        let mut out = Vec::new();
        process_path(&root, &file, &mut cache, &mut out);
        assert_eq!(out.len(), 1, "first sight emits");
        let VaultEvent::DefinitionUpdated { path, definition } = out.remove(0) else {
            panic!("expected a definition event");
        };
        assert_eq!(path, PathBuf::from("Scenes/Yarrow.md"));
        let Definition::Scene(scene) = definition else {
            panic!("expected a scene");
        };
        assert_eq!(scene.name, "Yarrow Hollow");

        // identical rewrite (e.g. the app echoing the file back) is a no-op
        out.clear();
        process_path(&root, &file, &mut cache, &mut out);
        assert!(out.is_empty(), "content-hash no-op filter must fire");

        // a real edit emits again
        fs::write(&file, SCENE.replace("Yarrow Hollow", "Yarrow Hollow II")).unwrap();
        process_path(&root, &file, &mut cache, &mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn invalid_definitions_emit_their_fault() {
        let dir = TempDir::new().unwrap();
        let (root, file) = rel(dir.path(), "Scenes/Yarrow.md");
        fs::write(&file, "---\ntype: scene\nname: [unclosed\n---\n").unwrap();

        let mut cache = HashMap::new();
        let mut out = Vec::new();
        process_path(&root, &file, &mut cache, &mut out);
        let VaultEvent::DefinitionInvalid { path, why } = out.remove(0) else {
            panic!("expected an invalid-definition event");
        };
        assert_eq!(path, PathBuf::from("Scenes/Yarrow.md"));
        assert!(why.contains("Scenes/Yarrow.md"), "the fault names the file: {why}");

        // fixing the file emits a normal update, not another invalid
        fs::write(&file, SCENE).unwrap();
        out.clear();
        process_path(&root, &file, &mut cache, &mut out);
        assert!(matches!(out.remove(0), VaultEvent::DefinitionUpdated { .. }));
    }

    #[test]
    fn deleted_definitions_emit_removal_and_a_recreated_file_emits_again() {
        let dir = TempDir::new().unwrap();
        let (root, file) = rel(dir.path(), "Scenes/Yarrow.md");
        fs::write(&file, SCENE).unwrap();

        let mut cache = HashMap::new();
        let mut out = Vec::new();
        process_path(&root, &file, &mut cache, &mut out);
        assert_eq!(out.len(), 1, "first sight");

        // gone: removal, and the hash cache forgets the path
        fs::remove_file(&file).unwrap();
        out.clear();
        process_path(&root, &file, &mut cache, &mut out);
        let VaultEvent::DefinitionRemoved { path } = out.remove(0) else {
            panic!("expected a removal event");
        };
        assert_eq!(path, PathBuf::from("Scenes/Yarrow.md"));
        assert!(!cache.contains_key(&path), "a recreated file must emit again");

        // recreated at the same path: a full event, not a suppressed no-op
        fs::write(&file, SCENE).unwrap();
        out.clear();
        process_path(&root, &file, &mut cache, &mut out);
        assert!(matches!(out.remove(0), VaultEvent::DefinitionUpdated { .. }));
    }

    #[test]
    fn assets_hash_derived_is_silent() {
        let dir = TempDir::new().unwrap();
        let (root, asset) = rel(dir.path(), "assets/maps/map.png");
        fs::write(&asset, b"pngbytes").unwrap();
        let (_, derived) = rel(dir.path(), "assets/derived/map.webp");
        fs::write(&derived, b"webpbytes").unwrap();

        let mut cache = HashMap::new();
        let mut out = Vec::new();
        process_path(&root, &asset, &mut cache, &mut out);
        process_path(&root, &derived, &mut cache, &mut out);

        assert_eq!(out.len(), 1, "derived paths are watch-excluded");
        let VaultEvent::AssetChanged { path, hash } = out.remove(0) else {
            panic!("expected an asset event");
        };
        assert_eq!(path, PathBuf::from("assets/maps/map.png"));
        assert_eq!(hash.len(), 64, "blake3 hex");
    }

    #[test]
    fn live_watcher_reports_a_definition_write() {
        let dir = TempDir::new().unwrap();
        let watcher = VaultWatcher::start(dir.path()).unwrap();

        fs::create_dir_all(dir.path().join("Scenes")).unwrap();
        // give the OS watcher a beat to register the new dir
        std::thread::sleep(Duration::from_millis(150));
        fs::write(dir.path().join("Scenes/Yarrow.md"), SCENE).unwrap();

        let mut seen = None;
        for _ in 0..20 {
            match watcher.events().recv_timeout(Duration::from_millis(300)) {
                Ok(event @ VaultEvent::DefinitionUpdated { .. }) => {
                    seen = Some(event);
                    break;
                }
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(e) => panic!("channel died: {e}"),
            }
        }
        assert!(seen.is_some(), "watcher never reported the definition");
    }
}
