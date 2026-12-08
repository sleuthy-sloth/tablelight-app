//! vtt-dev — temporary dev harness.
//!
//! Endpoints:
//! - `GET /health`                       → "ok"
//! - `GET /vault/<rel path>`             → raw asset bytes (traversal-guarded)
//! - `GET /api/definition?path=<rel.md>` → parsed + validated definition JSON
//! - `GET /api/actors`                   → map of actor slug → actor JSON
//! - `GET /api/state`                    → journal replay → current State JSON
//! - `POST /api/event`                   → apply + append `{author, event}` to
//!   the session journal; returns `{seq, hash}`. This is the authoritative
//!   write loop the Tauri IPC layer will own.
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
};
use vtt_core::defs::{Definition, Scene};
use vtt_core::{state_hash, Event};
use vtt_host::{journal, vault::parse_definition};

#[derive(Clone)]
struct Ctx {
    root: PathBuf,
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

/// Actor slugs match vault filenames lowercased and dash-joined, which is
/// also what the journal's `actor` field uses.
fn slugify(name: &str) -> String {
    name.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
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
    let mut files = Vec::new();
    collect_markdown(&ctx.root.join("Actors"), &mut files);

    let mut actors = serde_json::Map::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let rel = file
            .strip_prefix(&ctx.root)
            .unwrap_or(&file)
            .to_string_lossy()
            .into_owned();
        let Ok(Definition::Actor(actor)) = parse_definition(&text, &rel) else { continue };
        let slug = slugify(&actor.name);
        match serde_json::to_value(&actor) {
            Ok(value) => actors.insert(slug, value),
            Err(_) => continue,
        };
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

    let path = find_journal(&ctx.root)
        .unwrap_or_else(|| ctx.root.join(".vtt").join("session.ndjson"));
    let (mut journal, mut state) = match journal::Journal::open(&path) {
        Ok(opened) => opened,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let seq = match journal.append(&mut state, author, &event) {
        Ok(seq) => seq,
        Err(e) => return (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response(),
    };
    if let Err(e) = journal.sync() {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }
    Json(json!({ "seq": seq, "hash": state_hash(&state) })).into_response()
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
        .with_state(Ctx { root: root.clone() });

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
    fn slugify_matches_journal_actor_ids() {
        assert_eq!(slugify("Grimm Wedge"), "grimm-wedge");
        assert_eq!(slugify("  Goblin   Sentry "), "goblin-sentry");
        assert_eq!(slugify("Yarrow"), "yarrow");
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
