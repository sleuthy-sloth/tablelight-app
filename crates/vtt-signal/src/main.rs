//! vtt-signal — the minimal WebRTC signaling relay.
//!
//! The whole point of this server is to be forgettable: it forwards SDP
//! offers/answers and ICE candidates between the GM host and players for the
//! few seconds a handshake takes, then gets out of the way. It keeps no
//! state beyond live sockets and writes nothing to disk. Deploy targets:
//! a $4 VPS, a homelab box behind `tailscale funnel`, or anywhere that
//! speaks WebSockets.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

use axum::{
    extract::{Query, State, WebSocketUpgrade},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;

/// Room codes use an unambiguous alphabet: no 0/O, 1/I/L confusables when
/// read aloud across a table.
const ALPHABET: &str = "23456789ABCDEFGHJKMNPQRSTUVWXYZ";

pub fn valid_code(code: &str) -> bool {
    code.len() == 6 && code.chars().all(|c| ALPHABET.contains(c))
}

/// A connected peer. Identity is a plain counter — relay logic must never
/// depend on channel identity, only on this id.
struct Peer {
    id: u64,
    tx: mpsc::UnboundedSender<String>,
}

type Rooms = Arc<Mutex<HashMap<String, Vec<Peer>>>>;

fn next_peer_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[tokio::main]
async fn main() {
    let rooms: Rooms = Arc::new(Mutex::new(HashMap::new()));
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3001);

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/ws", get(ws_handler))
        .with_state(rooms);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind signaling port");
    println!("vtt-signal listening on ws://{addr}/ws?room=CODE");
    axum::serve(listener, app).await.expect("server error");
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(params): Query<HashMap<String, String>>,
    State(rooms): State<Rooms>,
) -> Response {
    let room = params
        .get("room")
        .map(|r| r.to_ascii_uppercase())
        .unwrap_or_default();

    if !valid_code(&room) {
        return (
            StatusCode::BAD_REQUEST,
            "missing or invalid room code (6 chars, unambiguous alphabet)",
        )
            .into_response();
    }
    ws.on_upgrade(move |socket| handle_socket(socket, rooms, room))
}

async fn handle_socket(socket: axum::extract::ws::WebSocket, rooms: Rooms, room: String) {
    let (mut sink, mut peer_stream) = socket.split();
    let (tx, mut outbound_rx) = mpsc::unbounded_channel::<String>();
    let id = next_peer_id();

    register(&rooms, &room, Peer { id, tx: tx.clone() });

    // Forward the room's broadcast queue into this peer's socket.
    let outbound = tokio::spawn(async move {
        while let Some(text) = outbound_rx.recv().await {
            if sink
                .send(axum::extract::ws::Message::Text(text.into()))
                .await
                .is_err()
            {
                break;
            }
        }
    });

    // Relay everything this peer says to the others in the room.
    while let Some(Ok(msg)) = peer_stream.next().await {
        match msg {
            axum::extract::ws::Message::Text(text) => {
                broadcast(&rooms, &room, text.as_str(), id);
            }
            axum::extract::ws::Message::Close(_) => break,
            _ => {}
        }
    }

    unregister(&rooms, &room, id);
    outbound.abort();
}

fn register(rooms: &Rooms, room: &str, peer: Peer) {
    rooms
        .lock()
        .expect("room lock poisoned")
        .entry(room.to_string())
        .or_default()
        .push(peer);
}

fn unregister(rooms: &Rooms, room: &str, id: u64) {
    let mut map = rooms.lock().expect("room lock poisoned");
    if let Some(peers) = map.get_mut(room) {
        peers.retain(|p| p.id != id);
        if peers.is_empty() {
            map.remove(room);
        }
    }
}

fn broadcast(rooms: &Rooms, room: &str, text: &str, sender_id: u64) {
    let map = rooms.lock().expect("room lock poisoned");
    if let Some(peers) = map.get(room) {
        for peer in peers {
            if peer.id != sender_id {
                let _ = peer.tx.send(text.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_codes_reject_ambiguity() {
        assert!(valid_code("A3K7NP"));
        assert!(!valid_code("A0O1IL")); // excluded glyphs
        assert!(!valid_code("a3k7np")); // lowercase not accepted
        assert!(!valid_code("SHORT"));
        assert!(!valid_code("WAYTOOLONG"));
    }

    #[test]
    fn peer_ids_are_unique() {
        assert_ne!(next_peer_id(), next_peer_id());
    }
}
