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
//! - `GET /api/actors`                   → map of actor id → actor JSON
//! - `GET /api/state`                    → journal replay → current State JSON
//! - `POST /api/event`                   → validate against the vault, apply,
//!   append; returns `{seq, hash}`. The authoritative write loop. Writers
//!   serialise through one `Mutex<Session>` (H3) so two racing requests can
//!   never assign the same sequence number.
//! - `GET /api/visibility`               → per-light visibility polygons for
//!   the scene (CPU sweep; fog is GM-authoritative state, docs §4).
//!
//! Reads still replay the journal fresh, so external edits land on the
//! next poll; wave 2 serves them from the snapshot-backed Session and
//! retires the poll (D7).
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
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use vtt_core::defs::{Definition, Scene};
use vtt_core::{state_hash, Event};
use vtt_host::{
    journal,
    session::Session,
    vault::{parse_definition, resolve, validate_event, Vault},
    HostError,
};

#[derive(Clone)]
struct Ctx {
    root: PathBuf,
    /// The single writer (H3): opened lazily on the first write, then kept
    /// for the process lifetime. Sequence numbers are assigned inside this
    /// lock, so two concurrent POSTs can never collide.
    session: Arc<Mutex<Option<Session>>>,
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
            let file =
                resolve(root, rel)
                    .ok_or_else(|| (StatusCode::NOT_FOUND, format!("no such file: {rel}")).into_response())?;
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
    let vault = match Vault::open(&ctx.root) {
        Ok(vault) => vault,
        Err(e) => return internal(e),
    };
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
    match journal::replay(&Vault::journal_path(&ctx.root)) {
        Ok((state, _)) => match serde_json::to_value(&state) {
            Ok(value) => Json(value).into_response(),
            Err(e) => internal(e),
        },
        Err(e) => internal(e),
    }
}

/// The authoritative write loop. Validates against a freshly scanned vault
/// (an actor deleted in Obsidian a second ago is already unplaceable — D14),
/// then applies through vtt-core and appends through the single writer.
async fn api_event(State(ctx): State<Ctx>, Json(body): Json<Value>) -> Response {
    let author = body.get("author").and_then(|v| v.as_str()).unwrap_or("gm");
    let Some(event_value) = body.get("event") else {
        return (StatusCode::BAD_REQUEST, "missing `event`").into_response();
    };
    let event: Event = match serde_json::from_value(event_value.clone()) {
        Ok(event) => event,
        Err(e) => return unprocessable(format!("unknown event: {e}")),
    };

    let vault = match Vault::open(&ctx.root) {
        Ok(vault) => vault,
        Err(e) => return internal(e),
    };

    let mut guard = match ctx.session.lock() {
        Ok(guard) => guard,
        Err(_) => return internal("session writer lock poisoned"),
    };
    if guard.is_none() {
        let opened = match Session::open(&Vault::journal_path(&ctx.root)) {
            Ok(opened) => opened,
            Err(e) => return internal(e),
        };
        if let Some(backup) = &opened.recovered_backup {
            eprintln!(
                "journal recovered: a torn final line was repaired; the pre-repair copy is at {}",
                backup.display()
            );
        }
        *guard = Some(opened.session);
    }
    let session = guard.as_mut().unwrap();

    if let Err(why) = validate_event(&vault, session.state(), &event) {
        return (StatusCode::UNPROCESSABLE_ENTITY, why).into_response();
    }
    let seq = match session.append(author, &event) {
        Ok(seq) => seq,
        // an event the state machine rejects is the caller's mistake
        Err(HostError::Apply(e)) => return unprocessable(e),
        Err(e) => return internal(e),
    };

    // one writer owns the state: the ack's hash comes from the same state
    // the append just advanced — no re-replay
    let hash = state_hash(session.state());
    Json(json!({ "seq": seq, "hash": hash })).into_response()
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
            session: Arc::new(Mutex::new(None)),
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
}
