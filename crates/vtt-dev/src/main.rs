//! vtt-dev — temporary dev harness.
//!
//! Thin HTTP routing over the host's real types (H2): every endpoint below
//! is a few lines around `Vault`, `Session`, and the journal — the same
//! code the Tauri IPC layer will own.
//!
//! Endpoints:
//! - `GET /health`                       → "ok"
//! - `GET /vault/<rel path>`             → raw asset bytes (traversal-guarded)
//! - `GET /api/definition?path=<rel.md>` → parsed + validated definition JSON
//! - `GET /api/actors`                   → map of actor id → actor JSON,
//!   served from the watcher-maintained index (D7)
//! - `GET /api/state`                    → current State from the Session's
//!   memory — no replay; refreshes from disk if the journal was replaced
//! - `POST /api/event`                   → validate against the vault, apply,
//!   append; returns `{seq, hash}`. The authoritative write loop. Writers
//!   serialise through one `Mutex<Session>` (H3) so two racing requests can
//!   never assign the same sequence number.
//! - `GET /api/events`                   → SSE push of vault events — the
//!   frontend's poll replacement (D7)
//! - `GET /api/visibility`               → per-light visibility polygons for
//!   the scene (CPU sweep; fog is GM-authoritative state, docs §4).
//!
//! Usage: `cargo run -p vtt-dev -- <vault-root>` (PORT env overrides 3100).

use axum::{
    extract::{Path as AxPath, Query, State},
    http::{header, StatusCode},
    response::{
        sse::{Event as SseEvent, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    convert::Infallible,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use vtt_core::defs::{Definition, Scene};
use vtt_core::{state_hash, Event};
use vtt_host::{
    session::Session,
    vault::{parse_definition, resolve, validate_event, Vault},
    HostError, VaultEvent,
};

#[derive(Clone)]
struct Ctx {
    root: PathBuf,
    /// The single writer (H3): opened once at startup and kept for the
    /// process lifetime. Reads serve its memory; writes assign sequence
    /// numbers inside this lock.
    session: Arc<Mutex<Session>>,
    /// The watcher-maintained vault index. Readers take the Arc and never
    /// block the scanner; the scanner swaps the whole Arc (D7).
    index: Arc<RwLock<Arc<Vault>>>,
    /// Fan-out of watcher events to SSE subscribers.
    events: tokio::sync::broadcast::Sender<VaultEvent>,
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

fn internal(e: impl std::fmt::Display) -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
}

fn unprocessable(e: impl std::fmt::Display) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response()
}

/// The scene to work with: `?path=` if given, else the vault's default
/// scene (`Campaign.md`'s `default_scene:`, else first scene by id — D5).
fn scene_from_params(root: &Path, params: &HashMap<String, String>) -> Result<Scene, Response> {
    match params.get("path") {
        Some(rel) => {
            let file = resolve(root, rel).ok_or_else(|| {
                (StatusCode::NOT_FOUND, format!("no such file: {rel}")).into_response()
            })?;
            let text = std::fs::read_to_string(&file).map_err(internal)?;
            let rel_display = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .to_string_lossy()
                .into_owned();
            match parse_definition(&text, &rel_display) {
                Ok(Definition::Scene(scene)) => Ok(scene),
                Ok(_) => Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    format!("{rel_display} is not a scene"),
                )
                    .into_response()),
                Err(e) => Err(unprocessable(e)),
            }
        }
        None => {
            let vault = Vault::open(root).map_err(internal)?;
            vault.default_scene().cloned().ok_or_else(|| {
                (StatusCode::NOT_FOUND, "no Scenes/*.md in vault".to_string()).into_response()
            })
        }
    }
}

async fn serve_file(State(ctx): State<Ctx>, AxPath(rel): AxPath<String>) -> Response {
    match resolve(&ctx.root, &rel) {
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
    let Some(file) = resolve(&ctx.root, rel) else {
        return (StatusCode::NOT_FOUND, format!("no such file: {rel}")).into_response();
    };
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) => return internal(e),
    };
    match parse_definition(&text, rel) {
        Ok(definition) => match serde_json::to_value(&definition) {
            Ok(value) => Json(value).into_response(),
            Err(e) => internal(e),
        },
        // pass the compiler-style message through untouched
        Err(e) => unprocessable(e),
    }
}

async fn api_actors(State(ctx): State<Ctx>) -> Response {
    let vault = Arc::clone(&*ctx.index.read().expect("index lock poisoned"));
    for problem in &vault.problems {
        eprintln!("vault problem: {}: {}", problem.path.display(), problem.why);
    }
    let mut actors = serde_json::Map::new();
    for def in vault.definitions.values() {
        if let Definition::Actor(actor) = &def.definition {
            let Ok(value) = serde_json::to_value(actor) else { continue };
            actors.insert(def.id.clone(), value);
        }
    }
    Json(Value::Object(actors)).into_response()
}

async fn api_state(State(ctx): State<Ctx>) -> Response {
    let mut guard = match ctx.session.lock() {
        Ok(guard) => guard,
        Err(_) => return internal("session lock poisoned"),
    };
    // stay honest about external journal changes (a git restore) — one
    // stat on the common path
    if let Err(e) = guard.refresh_if_externally_changed() {
        return internal(e);
    }
    match serde_json::to_value(guard.state()) {
        Ok(value) => Json(value).into_response(),
        Err(e) => internal(e),
    }
}

/// The authoritative write loop. Validates against the watcher-maintained
/// index (an actor deleted in Obsidian is unplaceable within the watcher's
/// debounce — D14), then applies through vtt-core and appends through the
/// single writer.
async fn api_event(State(ctx): State<Ctx>, Json(body): Json<Value>) -> Response {
    let author = body.get("author").and_then(|v| v.as_str()).unwrap_or("gm");
    let Some(event_value) = body.get("event") else {
        return (StatusCode::BAD_REQUEST, "missing `event`").into_response();
    };
    let event: Event = match serde_json::from_value(event_value.clone()) {
        Ok(event) => event,
        Err(e) => return unprocessable(format!("unknown event: {e}")),
    };

    let vault = Arc::clone(&*ctx.index.read().expect("index lock poisoned"));
    let mut guard = match ctx.session.lock() {
        Ok(guard) => guard,
        Err(_) => return internal("session writer lock poisoned"),
    };
    if let Err(why) = validate_event(&vault, guard.state(), &event) {
        return (StatusCode::UNPROCESSABLE_ENTITY, why).into_response();
    }
    let seq = match guard.append(author, &event) {
        Ok(seq) => seq,
        // an event the state machine rejects is the caller's mistake
        Err(HostError::Apply(e)) => return unprocessable(e),
        Err(e) => return internal(e),
    };

    // one writer owns the state: the ack's hash comes from the same state
    // the append just advanced — no re-replay
    let hash = state_hash(guard.state());
    Json(json!({ "seq": seq, "hash": hash })).into_response()
}

/// SSE push of vault events (D7): the frontend subscribes once instead of
/// polling. The Tauri shell replaces this endpoint with typed IPC.
async fn api_events(
    State(ctx): State<Ctx>,
) -> Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = ctx.events.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|item| match item {
        Ok(event) => {
            let data = serde_json::to_string(&event_json(&event)).unwrap_or_default();
            Some(Ok(SseEvent::default().event("vault").data(data)))
        }
        // lagged subscriber: skip what was missed; the next event carries
        // the viewer forward
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn event_json(event: &VaultEvent) -> Value {
    match event {
        VaultEvent::DefinitionUpdated { path, definition } => {
            let (id, name) = match definition {
                Definition::Scene(s) => (s.id.as_str(), s.name.as_str()),
                Definition::Actor(a) => (a.id.as_str(), a.name.as_str()),
            };
            json!({ "kind": "definition_updated", "path": path, "id": id, "name": name })
        }
        VaultEvent::DefinitionInvalid { path, why } => {
            json!({ "kind": "definition_invalid", "path": path, "why": why })
        }
        VaultEvent::DefinitionRemoved { path } => {
            json!({ "kind": "definition_removed", "path": path })
        }
        VaultEvent::AssetChanged { path, hash } => {
            json!({ "kind": "asset_changed", "path": path, "hash": hash })
        }
    }
}

async fn api_visibility(
    State(ctx): State<Ctx>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let scene = match scene_from_params(&ctx.root, &params) {
        Ok(scene) => scene,
        Err(response) => return response,
    };
    match serde_json::to_value(vtt_core::visibility::scene_light_fov(&scene)) {
        Ok(value) => Json(value).into_response(),
        Err(e) => internal(e),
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

    // the single writer, opened once at startup: recovery and the
    // snapshot fast-path are reported here, where the GM reads them
    let opened = match Session::open(&Vault::journal_path(&root)) {
        Ok(opened) => opened,
        Err(e) => panic!("journal: {e}"),
    };
    if let Some(backup) = &opened.recovered_backup {
        eprintln!(
            "journal recovered: a torn final line was repaired; the pre-repair copy is at {}",
            backup.display()
        );
    }
    if opened.snapshot_used {
        eprintln!(
            "state loaded from verified snapshot (seq {})",
            opened.session.state().seq
        );
    }
    let session = Arc::new(Mutex::new(opened.session));

    let (events_tx, _) = tokio::sync::broadcast::channel::<VaultEvent>(64);

    // the watcher (D7): OS events → broadcast to SSE subscribers, plus a
    // full rescan swapped into the shared index. Dev-scale scans are
    // milliseconds; the Tauri shell will do incremental refresh instead.
    let watcher = match vtt_host::watcher::VaultWatcher::start(&root) {
        Ok(w) => w,
        Err(e) => panic!("watcher: {e}"),
    };
    let btx = events_tx.clone();
    std::thread::spawn(move || {
        while let Ok(event) = watcher.events().recv() {
            let _ = btx.send(event);
        }
    });
    let index = Arc::new(RwLock::new(Arc::new(
        Vault::open(&root).expect("initial vault scan"),
    )));
    let index_writer = Arc::clone(&index);
    let refresh_root = root.clone();
    let mut refresh_rx = events_tx.subscribe();
    tokio::spawn(async move {
        loop {
            match refresh_rx.recv().await {
                Ok(_event) => match Vault::open(&refresh_root) {
                    Ok(fresh) => {
                        *index_writer.write().expect("index lock poisoned") = Arc::new(fresh);
                    }
                    Err(e) => eprintln!("rescan failed (index unchanged): {e}"),
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break, // channel closed = shutting down
            }
        }
    });

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/vault/{*path}", get(serve_file))
        .route("/api/definition", get(api_definition))
        .route("/api/actors", get(api_actors))
        .route("/api/state", get(api_state))
        .route("/api/event", post(api_event))
        .route("/api/events", get(api_events))
        .route("/api/visibility", get(api_visibility))
        .with_state(Ctx {
            root: root.clone(),
            session,
            index,
            events: events_tx,
        });

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind dev server port");
    println!(
        "vtt-dev serving {:?} on http://{addr}  (/api/* + /vault/*; SSE at /api/events)",
        root
    );
    axum::serve(listener, app).await.expect("server error");
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn event_json_names_the_definition() {
        use vtt_core::defs::{Actor, ActorCore, ActorKind, TokenSize, Vision, VisionMode};
        let actor = Actor {
            id: "grimm-wedge".into(),
            schema: 1,
            name: "Grimm Wedge".into(),
            kind: ActorKind::Pc,
            token: "t.png".into(),
            token_size: TokenSize::Medium,
            core: ActorCore {
                hp: 1,
                max_hp: 1,
                ac: 10,
                speed: 30,
                vision: Vision { range: 6, mode: VisionMode::Normal, tint: None },
            },
            system: None,
            conditions: vec![],
        };
        let json = event_json(&VaultEvent::DefinitionUpdated {
            path: PathBuf::from("Actors/Grimm.md"),
            definition: Definition::Actor(actor),
        });
        assert_eq!(json["kind"], "definition_updated");
        assert_eq!(json["id"], "grimm-wedge");
        assert_eq!(json["name"], "Grimm Wedge");

        let invalid = event_json(&VaultEvent::DefinitionInvalid {
            path: PathBuf::from("Journals/Broken.md"),
            why: "bad yaml".into(),
        });
        assert_eq!(invalid["kind"], "definition_invalid");
        assert_eq!(invalid["why"], "bad yaml");
    }
}
