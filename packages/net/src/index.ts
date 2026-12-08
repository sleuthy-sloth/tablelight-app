/**
 * Transport-agnostic peer seam. Phase 2 fills in the WebRTC adapter:
 *
 * - two DataChannels per peer: `state` (reliable, ordered — event
 *   envelopes, chat, rolls) and `bulk` (reliable, ordered — asset chunks,
 *   pumped under bufferedAmount backpressure: pause above 4 MB, resume
 *   below 1 MB; 16 KiB chunks because that is the only size every browser
 *   agrees on).
 * - reconnect = HELLO { room, client_id, last_seq } → snapshot + replay.
 *
 * Both the GM app and the player page speak this interface, so neither
 * knows it is talking to a browser WebRTC stack underneath.
 */

export type Channel = "state" | "bulk";

export interface PeerTransport {
  send(channel: Channel, payload: Uint8Array): void;
  onMessage(channel: Channel, handler: (data: Uint8Array) => void): void;
  onClose(handler: () => void): void;
  close(): void;
}

export type PeerRole = "gm" | "player";

export interface ConnectOptions {
  role: PeerRole;
  /** Six characters, unambiguous alphabet — see crates/vtt-signal. */
  roomCode: string;
  /** wss:// URL of a vtt-signal instance. */
  signalUrl: string;
}

export async function connect(_options: ConnectOptions): Promise<PeerTransport> {
  throw new Error(
    "Phase 2: WebRTC adapter not wired yet (signaling relay is live in crates/vtt-signal).",
  );
}
