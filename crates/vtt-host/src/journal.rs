//! The append-only session journal: NDJSON envelopes applied through the
//! vtt-core state machine.
//!
//! This is the log the whole sync design hangs off — save file, undo,
//! late-join replay, and divergence recovery are all the same file. The
//! write path validates by applying BEFORE serializing, so an event that
//! any peer would reject never reaches the disk.

use crate::{HostError, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use vtt_core::{Event, State};

/// One journal line: `{"seq":N,"ts":unix_ms,"author":"gm","event":{...}}`.
/// Timestamps live here, in the IO layer — the core never reads a clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub seq: u64,
    pub ts: u64,
    pub author: String,
    pub event: Event,
}

pub struct Journal {
    path: PathBuf,
    next_seq: u64,
    file: std::fs::File,
}

impl Journal {
    /// Opens (creating if needed) and replays the existing log.
    pub fn open(path: &Path) -> Result<(Self, State)> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let (state, _) = replay(path)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let next_seq = state.seq;
        Ok((Self { path: path.to_path_buf(), next_seq, file }, state))
    }

    /// Applies `event` to `state` first; only a valid event is appended.
    /// Returns the envelope seq (== `state.seq` after the apply).
    pub fn append(&mut self, state: &mut State, author: &str, event: &Event) -> Result<u64> {
        vtt_core::apply(state, event)?;
        let envelope = Envelope {
            seq: self.next_seq,
            ts: now_ms(),
            author: author.to_string(),
            event: event.clone(),
        };
        let mut line = serde_json::to_string(&envelope)?;
        line.push('\n');
        self.file.write_all(line.as_bytes())?;
        self.file.flush()?;
        self.next_seq += 1;
        Ok(envelope.seq)
    }

    /// fsync — called on snapshot boundaries, not every event: human-paced
    /// writes don't justify an SD-card fsync per token move.
    pub fn sync(&mut self) -> Result<()> {
        self.file.sync_data()?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Rebuild state from a journal file. Returns the state and the number of
/// applied events. Rejects seq gaps and events that fail to apply.
pub fn replay(path: &Path) -> Result<(State, usize)> {
    let mut state = State::default();
    if !path.exists() {
        return Ok((state, 0));
    }
    let raw = std::fs::read_to_string(path)?;
    let mut applied = 0usize;
    for (idx, line) in raw.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let line_no = idx + 1;
        let envelope: Envelope = serde_json::from_str(line).map_err(|e| HostError::CorruptJournal {
            seq: state.seq,
            why: format!("line {line_no} is not a valid envelope: {e}"),
        })?;
        if envelope.seq != state.seq {
            return Err(HostError::CorruptJournal {
                seq: envelope.seq,
                why: format!(
                    "line {line_no} carries seq {} but the state expects {}",
                    envelope.seq, state.seq
                ),
            });
        }
        vtt_core::apply(&mut state, &envelope.event).map_err(|e| HostError::CorruptJournal {
            seq: envelope.seq,
            why: e.to_string(),
        })?;
        applied += 1;
    }
    Ok((state, applied))
}

pub fn write_snapshot(path: &Path, state: &State) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec(state)?)?;
    Ok(())
}

pub fn load_snapshot(path: &Path) -> Result<State> {
    let raw = std::fs::read(path)?;
    Ok(serde_json::from_slice(&raw)?)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn demo_events() -> Vec<Event> {
        vec![
            Event::SceneOpened { scene: "yarrow-hollow".into() },
            Event::TokenPlaced {
                token: "t1".into(),
                actor: "grimm-wedge".into(),
                cell: (1, 1),
                hidden: false,
            },
            Event::TokenMoved { token: "t1".into(), to: (4, 4) },
            Event::DiceRolled { seed: 99, sides: 20, count: 3, modifier: 2 },
        ]
    }

    #[test]
    fn journal_replay_matches_live_state() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".vtt").join("session.ndjson");

        let (mut journal, mut live) = Journal::open(&path).unwrap();
        for event in demo_events() {
            journal.append(&mut live, "gm", &event).unwrap();
        }
        journal.sync().unwrap();

        let (replayed, applied) = replay(&path).unwrap();
        assert_eq!(applied, demo_events().len());
        assert_eq!(replayed, live);
        assert_eq!(vtt_core::state_hash(&replayed), vtt_core::state_hash(&live));
    }

    #[test]
    fn journal_open_replays_then_continues_the_seq() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");

        {
            let (mut journal, mut state) = Journal::open(&path).unwrap();
            journal.append(&mut state, "gm", &demo_events()[0]).unwrap();
        }
        let (mut journal, mut state) = Journal::open(&path).unwrap();
        assert_eq!(state.seq, 1);
        journal.append(&mut state, "gm", &demo_events()[1]).unwrap();
        assert_eq!(state.seq, 2);
        let (replayed, _) = replay(&path).unwrap();
        assert_eq!(replayed.seq, 2);
    }

    #[test]
    fn invalid_events_write_nothing() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        let (mut journal, mut state) = Journal::open(&path).unwrap();

        let before = std::fs::read_to_string(&path).unwrap_or_default().len();
        let err = journal
            .append(&mut state, "gm", &Event::TokenMoved { token: "ghost".into(), to: (0, 0) })
            .unwrap_err();
        assert!(err.to_string().contains("ghost"));
        let after = std::fs::read_to_string(&path).unwrap_or_default().len();
        assert_eq!(before, after, "a rejected event must not reach the disk");
    }

    #[test]
    fn corrupt_journals_are_detected() {
        let dir = TempDir::new().unwrap();

        // a torn final line (crash mid-write) is parse-level corruption
        let torn_path = dir.path().join("torn.ndjson");
        let (mut journal, mut state) = Journal::open(&torn_path).unwrap();
        journal.append(&mut state, "gm", &demo_events()[0]).unwrap();
        journal.append(&mut state, "gm", &demo_events()[1]).unwrap();
        drop(journal);
        let raw = std::fs::read_to_string(&torn_path).unwrap();
        let mut lines: Vec<&str> = raw.lines().collect();
        lines.truncate(1);
        let mut torn = lines.join("\n");
        torn.push_str("\n{\"seq\":1,\"ts\":0,\"author\":");
        std::fs::write(&torn_path, torn).unwrap();
        let err = replay(&torn_path).unwrap_err();
        assert!(err.to_string().contains("corrupt"), "{err}");
        // and the host refuses to OPEN a corrupt journal rather than skip it
        assert!(Journal::open(&torn_path).is_err());

        // a seq gap is corruption even when every line parses
        let gap_path = dir.path().join("gap.ndjson");
        let (mut journal, mut state) = Journal::open(&gap_path).unwrap();
        journal.append(&mut state, "gm", &demo_events()[0]).unwrap();
        drop(journal);
        let good = std::fs::read_to_string(&gap_path).unwrap();
        std::fs::write(&gap_path, good.replace("\"seq\":0", "\"seq\":5")).unwrap();
        let err = replay(&gap_path).unwrap_err();
        assert!(err.to_string().contains("expects"), "{err}");
    }

    #[test]
    fn snapshots_round_trip() {
        let dir = TempDir::new().unwrap();
        let snap = dir.path().join("snapshots").join("s1.json");

        let (mut journal, mut state) = Journal::open(&dir.path().join("session.ndjson")).unwrap();
        for event in demo_events() {
            journal.append(&mut state, "gm", &event).unwrap();
        }
        write_snapshot(&snap, &state).unwrap();
        let loaded = load_snapshot(&snap).unwrap();
        assert_eq!(loaded, state);
    }
}
