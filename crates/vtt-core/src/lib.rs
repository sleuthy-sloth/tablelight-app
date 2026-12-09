//! vtt-core — Tablelight's pure domain core.
//!
//! Rules of the crate, enforced by review and by tests:
//!
//! 1. No IO. No sockets, no filesystem, no clock reads. Timestamps and
//!    authorship ride on the envelope in the net layer, not on events.
//! 2. Deterministic. Same state + same events = same state, bit for bit.
//!    Maps are `BTreeMap` (never `HashMap` — iteration order would be a
//!    desync generator), randomness is derived from a seed via blake3.
//! 3. This exact crate is what the GM runs natively, what players run as
//!    wasm, and what the replay tests run. Divergence between peers is
//!    detected by comparing `state_hash`, not by squinting at behaviour.

pub mod defs;
pub mod visibility;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type ActorId = String; // slug, e.g. "grimm-wedge" — matches the vault filename
pub type TokenId = String;

/// Grid-cell coordinates. Abstract over grid type: square today, hex later
/// without touching event payloads.
pub type Cell = (i32, i32);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub actor: ActorId,
    pub cell: Cell,
    /// True while the GM is keeping this token from the players.
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Roll {
    pub sides: u32,
    pub dice: Vec<u32>,
    pub modifier: i32,
}

impl Roll {
    pub fn total(&self) -> i64 {
        self.dice.iter().map(|d| *d as i64).sum::<i64>() + self.modifier as i64
    }
}

/// The only way state ever changes. Serialized as the `event` field of an
/// envelope `{ seq, author, ts, event }` in the session log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// Opening a scene resets token placement; the roll log is session-wide
    /// and survives scene changes.
    SceneOpened { scene: String },
    TokenPlaced {
        token: TokenId,
        actor: ActorId,
        cell: Cell,
        hidden: bool,
    },
    TokenMoved { token: TokenId, to: Cell },
    TokenRemoved { token: TokenId },
    TokenVisibility { token: TokenId, hidden: bool },
    /// An authoritative roll. `seed` is drawn by the host; every peer derives
    /// the outcome from the seed, so a late joiner replaying the log
    /// reproduces every roll without anyone storing results.
    DiceRolled {
        seed: u64,
        sides: u32,
        count: u32,
        modifier: i32,
    },
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum ApplyError {
    #[error("unknown token `{0}`")]
    UnknownToken(TokenId),
    #[error("token `{0}` already exists")]
    DuplicateToken(TokenId),
    #[error("a die needs at least 2 sides, got {0}")]
    InvalidDie(u32),
    #[error("roll count {0} outside 1..=100")]
    InvalidRollCount(u32),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub seq: u64,
    pub scene: Option<String>,
    pub tokens: BTreeMap<TokenId, Token>,
    pub rolls: Vec<Roll>,
}

/// The single seam every peer shares. Pure and total: mutates `state` or
/// returns an error, never both, never anything else.
pub fn apply(state: &mut State, event: &Event) -> Result<(), ApplyError> {
    match event {
        Event::SceneOpened { scene } => {
            state.scene = Some(scene.clone());
            state.tokens.clear();
        }
        Event::TokenPlaced {
            token,
            actor,
            cell,
            hidden,
        } => {
            if state.tokens.contains_key(token) {
                return Err(ApplyError::DuplicateToken(token.clone()));
            }
            state.tokens.insert(
                token.clone(),
                Token {
                    actor: actor.clone(),
                    cell: *cell,
                    hidden: *hidden,
                },
            );
        }
        Event::TokenMoved { token, to } => {
            state
                .tokens
                .get_mut(token)
                .ok_or_else(|| ApplyError::UnknownToken(token.clone()))?
                .cell = *to;
        }
        Event::TokenRemoved { token } => {
            state
                .tokens
                .remove(token)
                .ok_or_else(|| ApplyError::UnknownToken(token.clone()))?;
        }
        Event::TokenVisibility { token, hidden } => {
            state
                .tokens
                .get_mut(token)
                .ok_or_else(|| ApplyError::UnknownToken(token.clone()))?
                .hidden = *hidden;
        }
        Event::DiceRolled {
            seed,
            sides,
            count,
            modifier,
        } => {
            if *sides < 2 {
                return Err(ApplyError::InvalidDie(*sides));
            }
            if *count == 0 || *count > 100 {
                return Err(ApplyError::InvalidRollCount(*count));
            }
            state.rolls.push(Roll {
                sides: *sides,
                dice: roll_dice(*seed, *sides, *count),
                modifier: *modifier,
            });
        }
    }
    state.seq += 1;
    Ok(())
}

/// Deterministic dice: blake3 in counter mode, rejection-sampled to avoid
/// modulo bias. Same seed, same dice — on every platform, forever.
pub fn roll_dice(seed: u64, sides: u32, count: u32) -> Vec<u32> {
    debug_assert!(sides >= 2, "callers validate via apply()");
    let usable = u32::MAX / sides * sides; // highest multiple of `sides`
    let mut out = Vec::with_capacity(count as usize);
    let mut counter: u32 = 0;
    while out.len() < count as usize {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&seed.to_le_bytes());
        hasher.update(&counter.to_le_bytes());
        let block = hasher.finalize();
        for chunk in block.as_bytes().chunks_exact(4) {
            if out.len() == count as usize {
                break;
            }
            let v = u32::from_le_bytes(chunk.try_into().expect("4-byte chunk"));
            if v < usable {
                out.push(v % sides + 1);
            }
        }
        counter = counter.wrapping_add(1);
    }
    out
}

/// Divergence detector. Peers compare this hash; a mismatch means a peer
/// applied a different history and gets a snapshot, not a shrug.
pub fn state_hash(state: &State) -> String {
    let bytes = serde_json::to_vec(state).expect("state serializes by construction");
    blake3::hash(&bytes).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(id: &str, cell: Cell) -> Event {
        Event::TokenPlaced {
            token: id.to_string(),
            actor: "grimm-wedge".into(),
            cell,
            hidden: false,
        }
    }

    #[test]
    fn token_lifecycle() {
        let mut s = State::default();
        apply(&mut s, &placed("t1", (0, 0))).unwrap();
        apply(&mut s, &Event::TokenMoved { token: "t1".into(), to: (2, 3) }).unwrap();
        assert_eq!(s.tokens["t1"].cell, (2, 3));
        apply(&mut s, &Event::TokenRemoved { token: "t1".into() }).unwrap();
        assert!(s.tokens.is_empty());
    }

    #[test]
    fn moving_an_unknown_token_is_an_error() {
        let mut s = State::default();
        assert_eq!(
            apply(&mut s, &Event::TokenMoved { token: "ghost".into(), to: (1, 1) }),
            Err(ApplyError::UnknownToken("ghost".into()))
        );
    }

    #[test]
    fn scene_open_clears_tokens_but_keeps_rolls() {
        let mut s = State::default();
        apply(&mut s, &placed("t1", (0, 0))).unwrap();
        apply(&mut s, &Event::DiceRolled { seed: 7, sides: 20, count: 1, modifier: 0 }).unwrap();
        apply(&mut s, &Event::SceneOpened { scene: "yarrow-hollow".into() }).unwrap();
        assert!(s.tokens.is_empty());
        assert_eq!(s.rolls.len(), 1);
        assert_eq!(s.scene.as_deref(), Some("yarrow-hollow"));
    }

    #[test]
    fn dice_are_deterministic_and_in_range() {
        let a = roll_dice(42, 6, 100);
        let b = roll_dice(42, 6, 100);
        assert_eq!(a, b);
        assert!(a.iter().all(|d| (1..=6).contains(d)));
        assert_ne!(a, roll_dice(43, 6, 100));
    }

    #[test]
    fn dice_reject_bad_input() {
        let mut s = State::default();
        assert_eq!(
            apply(&mut s, &Event::DiceRolled { seed: 1, sides: 1, count: 1, modifier: 0 }),
            Err(ApplyError::InvalidDie(1))
        );
        assert_eq!(
            apply(&mut s, &Event::DiceRolled { seed: 1, sides: 20, count: 0, modifier: 0 }),
            Err(ApplyError::InvalidRollCount(0))
        );
    }

    #[test]
    fn same_events_same_hash() {
        let events = vec![
            Event::SceneOpened { scene: "yarrow-hollow".into() },
            placed("t1", (1, 1)),
            placed("t2", (3, 0)),
            Event::TokenVisibility { token: "t2".into(), hidden: true },
            Event::TokenMoved { token: "t1".into(), to: (4, 4) },
            Event::DiceRolled { seed: 99, sides: 20, count: 3, modifier: 2 },
        ];
        let mut a = State::default();
        let mut b = State::default();
        for e in &events {
            apply(&mut a, e).unwrap();
            apply(&mut b, e).unwrap();
        }
        assert_eq!(state_hash(&a), state_hash(&b));
        // and a different history hashes differently
        let mut c = State::default();
        apply(&mut c, &events[0]).unwrap();
        apply(&mut c, &events[1]).unwrap();
        assert_ne!(state_hash(&a), state_hash(&c));
    }

    #[test]
    fn events_round_trip_through_json() {
        let e = Event::DiceRolled { seed: 5, sides: 6, count: 2, modifier: -1 };
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains(r#""type":"dice_rolled""#));
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), e);
    }
}
