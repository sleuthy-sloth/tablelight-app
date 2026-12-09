//! vtt-dev — temporary dev harness.
//!
//! Endpoints:
//! - `GET /health`                       → "ok"
//! - `GET /vault/<rel path>`             → raw asset bytes (traversal-guarded)
//! - `GET /api/definition?path=<rel.md>` → parsed + validated definition JSON
//! - `GET /api/actors`                   → map of actor id → actor JSON
//! - `GET /api/state`                    → journal replay → current State JSON
//! - `POST /api/event`                   → apply + append `{author, event}` to
//!   the session journal; returns `{seq, hash}`. This is the authoritative
//!   write loop the Tauri IPC layer will own. Writers are serialised by a
//!   process-wide lock so two racing requests can never assign the same
//!   sequence number (D1); wave 1's `Session` in vtt-host replaces this.
//! - `GET /api/visibility`               → per-light visibility polygons for
//!   the scene (CPU sweep; fog is GM-authoritative state, docs §4).
//!
//! Every state read replays the journal file fresh, so external edits land
//! on the next poll without special casing.
//!
//! Usage: `cargo run -p vtt-dev -- <vault-root>` (PORT env overrides 3100).

use axum::{
    extract::{Path as AxPath, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
};
use vtt_core::defs::{Definition, Scene};
use vtt_core::{state_hash, Event};
use vtt_host::{journal, vault::parse_definition, HostError};

#[derive(Clone)]
struct Ctx {
    root: PathBuf,
    /// Serialises journal writers: replay → apply → append happens inside
    /// this lock, so two concurrent POSTs can never assign the same seq
    /// (D1). Wave 1's `Session` in vtt-host replaces this.
    write_lock: Arc<Mutex<()>>,
}

/// Resolve a vault-relative request path, refusing any escape. Pure and
/// unit-tested — this guard is the only thing between the browser and the
/// rest of the filesystem.
fn resolve_safe(root: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() {
        return None;
    }
    let rel_path = Path::new(rel);
    for component in rel_path.components() {
        match component {
            Component::Normal(_) => {}
            _ => return None, // RootDir, Prefix, CurDir, ParentDir — reject
        }
    }
    let full = root.join(rel_path);
    if !full.is_file() {
        return None;
    }
    Some(full)
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ogg") => "audio/ogg",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// Index the vault's actors by their explicit frontmatter `id:` (H1, D4).
/// Identity is the id — never the display name, never the filename. Two
/// files claiming the same id produce a warning; the vault scan (wave 1)
/// turns that into a hard vault-level error with both paths.
fn index_actors(root: &Path) -> (serde_json::Map<String, Value>, Vec<String>) {
    let mut files = Vec::new();
    collect_markdown(&root.join("Actors"), &mut files);

    let mut actors = serde_json::Map::new();
    let mut warnings = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .into_owned();
        let Ok(Definition::Actor(actor)) = parse_definition(&text, &rel) else { continue };
        let id = actor.id.clone();
        if actors.contains_key(&id) {
            warnings.push(format!(
                "duplicate actor id `{id}` — the definition at {rel} shadows an earlier one; \
                 give one of them a distinct `id:`"
            ));
        }
        match serde_json::to_value(&actor) {
            Ok(value) => {
                actors.insert(id, value);
            }
            Err(_) => continue,
        };
    }
    (actors, warnings)
}

fn collect_markdown(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_markdown(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(path);
        }
    }
}

/// Newest session journal: `session.ndjson` wins, else max `session-*.ndjson`.
fn find_journal(root: &Path) -> Option<PathBuf> {
    let dir = root.join(".vtt");
    let mut best: Option<(String, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let name = path.file_name()?.to_string_lossy().into_owned();
        let is_session = name == "session.ndjson" || name.starts_with("session-");
        if path.extension().and_then(|e| e.to_str()) == Some("ndjson") && is_session {
            if best.as_ref().is_none_or(|(n, _)| name >= *n) {
                best = Some((name, path));
            }
        }
    }
    best.map(|(_, path)| path)
}

/// The scene to work with: `?path=` if given, else the first `Scenes/*.md`.
fn find_scene(ctx: &Ctx, params: &HashMap<String, String>) -> Result<Scene, Response> {
    let path = if let Some(rel) = params.get("path") {
        resolve_safe(&ctx.root, rel).ok_or_else(|| {
            (StatusCode::NOT_FOUND, format!("no such file: {rel}")).into_response()
        })?
    } else {
        let mut files = Vec::new();
        collect_markdown(&ctx.root.join("Scenes"), &mut files);
        files
            .into_iter()
            .next()
            .ok_or_else(|| (StatusCode::NOT_FOUND, "no Scenes/*.md in vault").into_response())?
    };
    let rel = path
        .strip_prefix(&ctx.root)
        .unwrap_or(&path)
        .to_string_lossy()
        .into_owned();
    let text = std::fs::read_to_string(&path)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response())?;
    match parse_definition(&text, &rel) {
        Ok(Definition::Scene(scene)) => Ok(scene),
        Ok(_) => Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("{rel} is not a scene"),
        )
            .into_response()),
        Err(e) => Err((StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response()),
    }
}

async fn serve_file(State(ctx): State<Ctx>, AxPath(rel): AxPath<String>) -> Response {
    match resolve_safe(&ctx.root, &rel) {
        Some(file) => match std::fs::read(&file) {
            Ok(bytes) => ([(header::CONTENT_TYPE, mime_for(&file))], bytes).into_response(),
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        },
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn api_definition(
    State(ctx): State<Ctx>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let Some(rel) = params.get("path") else {
        return (StatusCode::BAD_REQUEST, "missing ?path=").into_response();
    };
    let Some(file) = resolve_safe(&ctx.root, rel) else {
        return (StatusCode::NOT_FOUND, format!("no such file: {rel}")).into_response();
    };
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match parse_definition(&text, rel) {
        Ok(definition) => match serde_json::to_value(&definition) {
            Ok(value) => Json(value).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        // pass the compiler-style message through untouched
        Err(e) => (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response(),
    }
}

async fn api_actors(State(ctx): State<Ctx>) -> Response {
    let (actors, warnings) = index_actors(&ctx.root);
    for warning in &warnings {
        eprintln!("vault warning: {warning}");
    }
    Json(Value::Object(actors)).into_response()
}

async fn api_state(State(ctx): State<Ctx>) -> Response {
    match find_journal(&ctx.root) {
        Some(path) => match journal::replay(&path) {
            Ok((state, _)) => match serde_json::to_value(&state) {
                Ok(value) => Json(value).into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
            },
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        None => Json(json!({ "seq": 0, "scene": null, "tokens": {}, "rolls": [] }))
            .into_response(),
    }
}

/// The authoritative write path. The writer lock serialises
/// replay → apply → append so sequence numbers stay unique even when two
/// requests race (D1). Returns the envelope seq; the append is fsynced
/// before it returns (ADR 0009), so a returned seq is durable.
fn write_event(
    root: &Path,
    lock: &Mutex<()>,
    author: &str,
    event: &Event,
) -> Result<u64, HostError> {
    let _writer = lock.lock().expect("journal writer lock poisoned");
    let path = find_journal(root)
        .unwrap_or_else(|| root.join(".vtt").join("session.ndjson"));
    let mut opened = journal::Journal::open(&path)?;
    if let Some(backup) = &opened.recovered_backup {
        eprintln!(
            "journal recovered: a torn final line was repaired; the pre-repair copy is at {}",
            backup.display()
        );
    }
    opened.journal.append(&mut opened.state, author, event)
}

/// The authoritative write loop. Applies through vtt-core first — an event
/// any peer would reject never touches the journal.
async fn api_event(State(ctx): State<Ctx>, Json(body): Json<Value>) -> Response {
    let author = body.get("author").and_then(|v| v.as_str()).unwrap_or("gm");
    let Some(event_value) = body.get("event") else {
        return (StatusCode::BAD_REQUEST, "missing `event`").into_response();
    };
    let event: Event = match serde_json::from_value(event_value.clone()) {
        Ok(event) => event,
        Err(e) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("unknown event: {e}"),
            )
                .into_response()
        }
    };

    let seq = match write_event(&ctx.root, &ctx.write_lock, author, &event) {
        Ok(seq) => seq,
        // an event the state machine rejects is the caller's mistake
        Err(HostError::Apply(e)) => {
            return (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response()
        }
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };

    // the ack's hash is recomputed from the disk state, so it reflects
    // exactly what a fresh reader would see (wave 1 serves it from memory)
    let hash = find_journal(&ctx.root)
        .and_then(|path| journal::replay(&path).ok())
        .map(|(state, _)| state_hash(&state))
        .unwrap_or_default();
    Json(json!({ "seq": seq, "hash": hash })).into_response()
}

async fn api_visibility(
    State(ctx): State<Ctx>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let scene = match find_scene(&ctx, &params) {
        Ok(scene) => scene,
        Err(response) => return response,
    };
    match serde_json::to_value(vtt_core::visibility::scene_light_fov(&scene)) {
        Ok(value) => Json(value).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[tokio::main]
async fn main() {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let root = root
        .canonicalize()
        .unwrap_or_else(|e| panic!("vault root {:?}: {e}", std::env::args().nth(1)));
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3100);

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/vault/{*path}", get(serve_file))
        .route("/api/definition", get(api_definition))
        .route("/api/actors", get(api_actors))
        .route("/api/state", get(api_state))
        .route("/api/event", post(api_event))
        .route("/api/visibility", get(api_visibility))
        .with_state(Ctx {
            root: root.clone(),
            write_lock: Arc::new(Mutex::new(())),
        });

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind dev server port");
    println!(
        "vtt-dev serving {:?} on http://{addr}  (/api/* + /vault/*)",
        root
    );
    axum::serve(listener, app).await.expect("server error");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actors_are_indexed_by_frontmatter_id_not_display_name() {
        let dir = tempfile::tempdir().unwrap();
        let actors = dir.path().join("Actors").join("PCs");
        std::fs::create_dir_all(&actors).unwrap();
        let mk = |name: &str, id: &str| {
            format!(
                "---\ntype: actor\nid: {id}\nschema: 1\nname: {name}\nkind: pc\ntoken: t.png\ncore:\n  hp: 1\n  max_hp: 1\n  ac: 10\n  speed: 30\n  vision:\n    range: 6\n    mode: normal\n---\n"
            )
        };
        std::fs::write(actors.join("A.md"), mk("Grimm Wedge", "grimm-wedge")).unwrap();
        std::fs::write(
            actors.join("B.md"),
            mk("Grimm Wedge the Elder", "grimm-wedge-elder"),
        )
        .unwrap();

        let (indexed, warnings) = index_actors(dir.path());
        assert_eq!(indexed.len(), 2, "both actors, keyed by id");
        assert!(indexed.contains_key("grimm-wedge"));
        assert!(indexed.contains_key("grimm-wedge-elder"));
        assert!(warnings.is_empty(), "{warnings:?}");

        // D4's regression test: renaming the display name does not move
        // the identity, so every historical event keeps resolving
        std::fs::write(
            actors.join("A.md"),
            mk("G. Wedge-Ashenfallow", "grimm-wedge"),
        )
        .unwrap();
        let (indexed, _) = index_actors(dir.path());
        assert!(
            indexed.contains_key("grimm-wedge"),
            "the id survives a display-name rename"
        );

        // duplicate ids warn instead of silently shadowing
        std::fs::write(actors.join("C.md"), mk("Grimm Wedge", "grimm-wedge")).unwrap();
        let (_, warnings) = index_actors(dir.path());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("duplicate actor id `grimm-wedge`"));
    }

    #[test]
    fn concurrent_writers_leave_a_contiguous_log() {
        let dir = tempfile::tempdir().unwrap();
        let lock = Arc::new(Mutex::new(()));
        let mut handles = Vec::new();
        for thread in 0..8u64 {
            let lock = Arc::clone(&lock);
            let root = dir.path().to_path_buf();
            handles.push(std::thread::spawn(move || {
                for i in 0..10u64 {
                    let event = Event::DiceRolled {
                        seed: thread * 1000 + i,
                        sides: 6,
                        count: 1,
                        modifier: 0,
                    };
                    write_event(&root, &lock, "gm", &event)
                        .unwrap_or_else(|e| panic!("thread {thread} event {i}: {e}"));
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }

        let path = find_journal(dir.path()).unwrap();
        let (state, applied) = journal::replay(&path).unwrap();
        assert_eq!(applied, 80, "every concurrent write landed exactly once");
        assert_eq!(state.seq, 80, "sequence numbers are contiguous and unique");
        assert_eq!(state.rolls.len(), 80);
    }

    #[test]
    fn mime_by_extension() {
        fn p(n: &str) -> &Path {
            Path::new(n)
        }
        assert_eq!(mime_for(p("map.webp")), "image/webp");
        assert_eq!(mime_for(p("map.PNG")), "image/png");
        assert_eq!(mime_for(p("amb.ogg")), "audio/ogg");
        assert_eq!(mime_for(p("unknown.xyz")), "application/octet-stream");
    }

    #[test]
    fn traversal_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Scenes")).unwrap();
        std::fs::write(dir.path().join("Scenes").join("ok.md"), "x").unwrap();

        assert!(resolve_safe(dir.path(), "Scenes/ok.md").is_some());
        assert!(resolve_safe(dir.path(), "../outside.md").is_none());
        assert!(resolve_safe(dir.path(), "Scenes/../../secret").is_none());
        assert!(resolve_safe(dir.path(), "/etc/passwd").is_none());
        assert!(resolve_safe(dir.path(), "").is_none());
        assert!(resolve_safe(dir.path(), "Scenes").is_none(), "directories are not files");
        assert!(resolve_safe(dir.path(), "Scenes/missing.md").is_none());
    }

    #[test]
    fn journal_discovery_prefers_newest_named_session() {
        let dir = tempfile::tempdir().unwrap();
        let vtt = dir.path().join(".vtt");
        std::fs::create_dir_all(&vtt).unwrap();
        std::fs::write(vtt.join("session-2026-12-01.ndjson"), "").unwrap();
        std::fs::write(vtt.join("session-2026-12-08.ndjson"), "").unwrap();
        std::fs::write(vtt.join("snapshots.json"), "").unwrap();

        assert_eq!(
            find_journal(dir.path()).unwrap(),
            vtt.join("session-2026-12-08.ndjson")
        );

        std::fs::write(vtt.join("session.ndjson"), "").unwrap();
        assert_eq!(find_journal(dir.path()).unwrap(), vtt.join("session.ndjson"));
    }

    #[test]
    fn events_parse_from_envelope_json() {
        let body: Value = serde_json::json!({
            "author": "gm",
            "event": { "type": "token_moved", "token": "grimm", "to": [5, 7] }
        });
        let event: Event = serde_json::from_value(body["event"].clone()).unwrap();
        assert_eq!(event, Event::TokenMoved { token: "grimm".into(), to: (5, 7) });

        let garbage: Value = serde_json::json!({ "type": "summon_dragon" });
        assert!(serde_json::from_value::<Event>(garbage).is_err());
    }
}
