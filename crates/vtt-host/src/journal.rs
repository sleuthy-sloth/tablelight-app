//! The append-only session journal: NDJSON envelopes applied through the
//! vtt-core state machine.
//!
//! This is the log the whole sync design hangs off — save file, undo,
//! late-join replay, and divergence recovery are all the same file. The
//! write path validates by applying BEFORE serializing, so an event that
//! any peer would reject never reaches the disk.
//!
//! Durability policy (ADR 0009): every append is `sync_data`-ed before it
//! returns, and the caller may only treat the event as committed after
//! that. A torn write is worse than a slow token drop.
//!
//! Crash recovery (D2): a torn FINAL line — bytes after the last newline
//! that do not parse as an envelope — is repaired on open. The full file
//! is first copied to `<name>.recovered-<ts>`, then the journal is
//! truncated to the last good newline, and the recovery is reported to
//! the caller. Corruption anywhere else, or a complete-but-garbage line,
//! still refuses the file: that is not a torn write, that is damage.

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

#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    next_seq: u64,
    file: std::fs::File,
}

/// What `Journal::open` found. `recovered_backup` is set when a torn final
/// line was repaired; the UI reports it once, plainly, and keeps the file.
#[derive(Debug)]
pub struct Opened {
    pub journal: Journal,
    pub state: State,
    pub recovered_backup: Option<PathBuf>,
}

impl Journal {
    /// Opens (creating if needed), repairs a torn tail, and replays the
    /// existing log.
    pub fn open(path: &Path) -> Result<Opened> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let recovered_backup = recover_torn_tail(path)?;
        let (state, _) = replay(path)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let next_seq = state.seq;
        Ok(Opened {
            journal: Journal { path: path.to_path_buf(), next_seq, file },
            state,
            recovered_backup,
        })
    }

    /// Applies `event` to `state` first; only a valid event is appended.
    /// Returns the envelope seq (== `state.seq` before the apply). The
    /// event is durable (fsynced) before this returns — ADR 0009.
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
        self.file.sync_data()?;
        self.next_seq += 1;
        Ok(envelope.seq)
    }

    /// Redundant since append fsyncs internally; kept for callers that
    /// want to force a flush at a boundary of their own.
    pub fn sync(&mut self) -> Result<()> {
        self.file.sync_data()?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Repair a torn final write, per D2. Returns the backup path when a
/// repair happened.
///
/// - File ends with a newline: every line is complete; `replay` decides
///   whether any of them is garbage (that is damage, not a torn write —
///   refuse, as before).
/// - File does not end with a newline: the bytes after the last newline
///   are a torn write. If they parse as a complete envelope, keep them
///   and just re-terminate the line. Otherwise back up the whole file,
///   truncate to the last good newline, and report.
pub fn recover_torn_tail(path: &Path) -> Result<Option<PathBuf>> {
    let raw = match std::fs::read(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if raw.is_empty() || raw.last() == Some(&b'\n') {
        return Ok(None);
    }

    let last_newline = raw.iter().rposition(|&b| b == b'\n');
    let fragment = &raw[last_newline.map_or(0, |i| i + 1)..];

    // A complete envelope that merely lost its newline: keep the event,
    // re-terminate the line so the next append cannot concatenate onto it.
    if !fragment.is_empty() && serde_json::from_slice::<Envelope>(fragment).is_ok() {
        let mut file = std::fs::OpenOptions::new().append(true).open(path)?;
        file.write_all(b"\n")?;
        file.sync_data()?;
        return Ok(None);
    }

    // Torn: copy the whole file (torn bytes included) to a backup, then
    // truncate the live file to the last good newline. The truncation is
    // fsynced too — a second crash must not un-do the first repair.
    let ts = now_ms();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "session.ndjson".into());
    let backup = path.with_file_name(format!("{file_name}.recovered-{ts}"));
    std::fs::copy(path, &backup)?;
    let keep = last_newline.map_or(0, |i| i + 1);
    let mut file = std::fs::OpenOptions::new().write(true).open(path)?;
    file.set_len(keep as u64)?;
    file.sync_data()?;
    Ok(Some(backup))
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

/// Snapshot write, atomic per D3: temp file in the same directory, fsync,
/// rename over the target. A crash mid-write leaves a `.tmp-*` file that
/// no reader ever opens; the previous snapshot stays intact.
pub fn write_snapshot(path: &Path, state: &State) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let stem = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "snapshot.json".into());
    let tmp = path.with_file_name(format!("{stem}.tmp-{}", std::process::id()));
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec(state)?)?;
        file.sync_data()?;
    }
    std::fs::rename(&tmp, path)?;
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

    fn write_events(path: &Path, events: &[Event]) {
        let mut opened = Journal::open(path).unwrap();
        for event in events {
            opened.journal.append(&mut opened.state, "gm", event).unwrap();
        }
    }

    #[test]
    fn journal_replay_matches_live_state() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(".vtt").join("session.ndjson");

        let mut opened = Journal::open(&path).unwrap();
        for event in demo_events() {
            opened.journal.append(&mut opened.state, "gm", &event).unwrap();
        }

        let (replayed, applied) = replay(&path).unwrap();
        assert_eq!(applied, demo_events().len());
        assert_eq!(replayed, opened.state);
        assert_eq!(
            vtt_core::state_hash(&replayed),
            vtt_core::state_hash(&opened.state)
        );
    }

    #[test]
    fn journal_open_replays_then_continues_the_seq() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");

        write_events(&path, &demo_events()[..1]);
        let mut opened = Journal::open(&path).unwrap();
        assert_eq!(opened.state.seq, 1);
        opened.journal.append(&mut opened.state, "gm", &demo_events()[1]).unwrap();
        assert_eq!(opened.state.seq, 2);
        let (replayed, _) = replay(&path).unwrap();
        assert_eq!(replayed.seq, 2);
    }

    #[test]
    fn invalid_events_write_nothing() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        let mut opened = Journal::open(&path).unwrap();

        let before = std::fs::read_to_string(&path).unwrap_or_default().len();
        let err = opened
            .journal
            .append(
                &mut opened.state,
                "gm",
                &Event::TokenMoved { token: "ghost".into(), to: (0, 0) },
            )
            .unwrap_err();
        assert!(err.to_string().contains("ghost"));
        let after = std::fs::read_to_string(&path).unwrap_or_default().len();
        assert_eq!(before, after, "a rejected event must not reach the disk");
    }

    #[test]
    fn a_torn_tail_recovers_with_a_backup() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        write_events(&path, &demo_events()[..3]);
        drop_reopen_check(&path, 3);

        // simulate a crash mid-write: two good lines kept, then a fragment
        let raw = std::fs::read_to_string(&path).unwrap();
        let mut torn = raw.lines().take(2).collect::<Vec<_>>().join("\n");
        torn.push_str("\n{\"seq\":2,\"ts\":0,\"author\":");
        std::fs::write(&path, torn).unwrap();

        let mut opened = Journal::open(&path).unwrap();
        assert_eq!(opened.state.seq, 2, "the good lines survive");
        let backup = opened.recovered_backup.expect("a backup must exist");
        assert!(backup.exists());
        let backup_text = std::fs::read_to_string(&backup).unwrap();
        assert!(
            backup_text.contains("\"author\":"),
            "the backup keeps the torn bytes: {backup_text}"
        );

        // the repaired file continues cleanly; no torn bytes concatenate
        opened
            .journal
            .append(
                &mut opened.state,
                "gm",
                &Event::DiceRolled { seed: 1, sides: 6, count: 1, modifier: 0 },
            )
            .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for line in text.lines() {
            serde_json::from_str::<Envelope>(line)
                .unwrap_or_else(|e| panic!("line must parse after recovery: {line:?}: {e}"));
        }
        let (replayed, applied) = replay(&path).unwrap();
        assert_eq!(applied, 3);
        assert_eq!(replayed.seq, 3);
    }

    #[test]
    fn a_complete_but_unterminated_line_is_kept_and_reterminated() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        write_events(&path, &demo_events()[..3]);

        // crash after the JSON bytes landed but before the newline did
        let raw = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, raw.trim_end()).unwrap();

        let opened = Journal::open(&path).unwrap();
        assert_eq!(opened.state.seq, 3, "the complete event is kept");
        assert!(opened.recovered_backup.is_none(), "nothing needed repair");
        assert_eq!(
            std::fs::read(&path).unwrap().last(),
            Some(&b'\n'),
            "the line is re-terminated so appends cannot concatenate onto it"
        );
        let (replayed, applied) = replay(&path).unwrap();
        assert_eq!(applied, 3);
        assert_eq!(replayed.seq, 3);
    }

    #[test]
    fn mid_file_corruption_still_refuses() {
        let dir = TempDir::new().unwrap();

        // a garbage COMPLETE line (file ends with a newline) is damage,
        // not a torn write — refuse, as before
        let bad_path = dir.path().join("bad.ndjson");
        write_events(&bad_path, &demo_events()[..2]);
        let raw = std::fs::read_to_string(&bad_path).unwrap();
        let mut lines: Vec<&str> = raw.lines().collect();
        lines[0] = "this is not json";
        let mut damaged = lines.join("\n");
        damaged.push('\n');
        std::fs::write(&bad_path, damaged).unwrap();
        let opened = Journal::open(&bad_path);
        assert!(opened.is_err(), "complete garbage lines are refused");
        assert!(
            std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|e| e.ok())
                .all(|e| !e.file_name().to_string_lossy().contains("recovered")),
            "no backup is created for damage that was not repaired"
        );

        // a seq gap is corruption even when every line parses
        let gap_path = dir.path().join("gap.ndjson");
        write_events(&gap_path, &demo_events()[..1]);
        let good = std::fs::read_to_string(&gap_path).unwrap();
        std::fs::write(&gap_path, good.replace("\"seq\":0", "\"seq\":5")).unwrap();
        let err = replay(&gap_path).unwrap_err();
        assert!(err.to_string().contains("expects"), "{err}");
    }

    #[test]
    fn an_empty_journal_ended_by_a_lone_torn_first_line_recovers_to_empty() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        std::fs::write(&path, "{\"seq\":0,\"ts\":").unwrap();

        let mut opened = Journal::open(&path).unwrap();
        assert_eq!(opened.state.seq, 0);
        assert!(opened.recovered_backup.is_some(), "the torn bytes are kept");
        assert!(std::fs::metadata(&path).unwrap().len() == 0, "truncated to empty");
        opened
            .journal
            .append(
                &mut opened.state,
                "gm",
                &Event::DiceRolled { seed: 2, sides: 6, count: 1, modifier: 0 },
            )
            .unwrap();
        assert_eq!(replay(&path).unwrap().0.seq, 1);
    }

    #[test]
    fn snapshots_are_written_atomically() {
        let dir = TempDir::new().unwrap();
        let snap = dir.path().join("snapshots").join("s1.json");

        let mut opened = Journal::open(&dir.path().join("session.ndjson")).unwrap();
        for event in demo_events() {
            opened.journal.append(&mut opened.state, "gm", &event).unwrap();
        }

        // a leftover temp file from a crashed snapshot write is not in the
        // way and is not confused with the real snapshot
        std::fs::create_dir_all(snap.parent().unwrap()).unwrap();
        std::fs::write(
            dir.path().join("snapshots").join("s1.json.tmp-999999"),
            b"half written garbage",
        )
        .unwrap();

        write_snapshot(&snap, &opened.state).unwrap();
        assert_eq!(load_snapshot(&snap).unwrap(), opened.state);

        // this process's own temp file is consumed by the rename; a crashed
        // writer's temp file may remain — no reader ever opens it, which is
        // the guarantee D3 actually needs
        let own_tmp = dir
            .path()
            .join("snapshots")
            .join(format!("s1.json.tmp-{}", std::process::id()));
        assert!(!own_tmp.exists(), "this write's temp file was renamed away");
        assert_eq!(
            load_snapshot(&snap).unwrap(),
            opened.state,
            "a stale temp file never affects the loaded snapshot"
        );
    }

    /// Helper used by the torn-tail test: reopen once so the journal file
    /// handle is dropped and the on-disk bytes are what later readers see.
    fn drop_reopen_check(_path: &Path, _expected_seq: u64) {
        // re-opening and dropping verifies the file round-trips; the actual
        // assertions live in the callers via replay()
        let opened = Journal::open(_path).unwrap();
        assert_eq!(opened.state.seq, _expected_seq);
    }
}
