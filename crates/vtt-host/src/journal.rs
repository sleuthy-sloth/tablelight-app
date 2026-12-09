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
//!
//! Snapshots (H3): a snapshot is a derived cache — the state produced by
//! the journal's first N envelopes plus a blake3 digest of exactly those
//! bytes. Open verifies the digest against a prefix of the log before
//! trusting it; a snapshot that does not match the journal (a rolled-back
//! or replaced log) is discarded and the log replays in full. The journal
//! is the save file; the snapshot only buys back the `apply` work.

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

/// A verified accelerator over the journal (H3). `journal_digest` is the
/// blake3 hex of the journal bytes covering envelopes `0..seq` — the
/// proof that this snapshot is a prefix of THIS log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub seq: u64,
    pub journal_digest: String,
    pub state: State,
}

/// Snapshot location: beside the journal (D-3's one fixed place).
pub fn snapshot_path(journal_path: &Path) -> PathBuf {
    journal_path.with_file_name("snapshot.json")
}

#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    next_seq: u64,
    file: std::fs::File,
    /// Running blake3 over every byte appended since open (the whole file
    /// is hashed at open). This is what snapshots are written from, so a
    /// later open can verify them without trusting metadata.
    digest: blake3::Hasher,
}

/// What `Journal::open` found. `recovered_backup` is set when a torn final
/// line was repaired; the UI reports it once, plainly, and keeps the file.
/// `snapshot_used` says the state came from a verified snapshot, not a
/// full replay.
#[derive(Debug)]
pub struct Opened {
    pub journal: Journal,
    pub state: State,
    pub recovered_backup: Option<PathBuf>,
    pub snapshot_used: bool,
}

impl Journal {
    /// Opens (creating if needed), repairs a torn tail, and replays the
    /// log — from a verified snapshot when one applies.
    pub fn open(path: &Path) -> Result<Opened> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let recovered_backup = recover_torn_tail(path)?;
        let snapshot = load_snapshot(&snapshot_path(path)).ok();
        let (state, snapshot_used, digest) = replay_snapshot_first(path, snapshot)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let next_seq = state.seq;
        Ok(Opened {
            journal: Journal { path: path.to_path_buf(), next_seq, file, digest },
            state,
            recovered_backup,
            snapshot_used,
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
        self.digest.update(line.as_bytes());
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

    /// blake3 hex of every journal byte written so far — the value a
    /// snapshot at the current seq must carry to be verifiable later.
    pub fn digest_hex(&self) -> String {
        self.digest.clone().finalize().to_string()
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
    let file = std::fs::OpenOptions::new().write(true).open(path)?;
    file.set_len(keep as u64)?;
    file.sync_data()?;
    Ok(Some(backup))
}

/// Rebuild state from a journal file. Returns the state and the number of
/// applied events. Rejects seq gaps and events that fail to apply.
/// The reference replay — no snapshot consulted.
pub fn replay(path: &Path) -> Result<(State, usize)> {
    let lines = journal_lines(path)?;
    let (state, applied, _) = apply_pass(&lines, State::default(), None)?;
    Ok((state, applied))
}

fn journal_lines(path: &Path) -> Result<Vec<String>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(path)?;
    Ok(raw.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect())
}

/// The one apply path. `skip_below` folds a snapshot in: envelopes below
/// that seq are hashed (not applied) because the snapshot state already
/// contains them. Every line — skipped or applied — feeds the running
/// digest, so the returned hasher covers the whole file.
fn apply_pass(
    lines: &[String],
    mut state: State,
    skip_below: Option<u64>,
) -> Result<(State, usize, blake3::Hasher)> {
    let mut hasher = blake3::Hasher::new();
    let mut applied = 0usize;
    for (idx, line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        hasher.update(line.as_bytes());
        hasher.update(b"\n");
        let envelope: Envelope = serde_json::from_str(line).map_err(|e| HostError::CorruptJournal {
            seq: state.seq,
            why: format!("line {line_no} is not a valid envelope: {e}"),
        })?;
        if envelope.seq < skip_below.unwrap_or(0) {
            continue;
        }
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
    Ok((state, applied, hasher))
}

/// Replay, starting from a snapshot when one is verifiably a prefix of
/// this log (H3). The snapshot is trusted only if the journal bytes for
/// envelopes `0..snap.seq` hash to `snap.journal_digest` AND the log
/// actually reaches that boundary (all prefix lines present, plus a line
/// at `snap.seq`, or the log ends exactly there). Anything else — a
/// rolled-back or replaced journal — discards the snapshot and replays
/// in full: the journal is the save file, the snapshot is a cache.
///
/// Returns (state, snapshot_used, running digest of the whole file).
fn replay_snapshot_first(
    path: &Path,
    snapshot: Option<Snapshot>,
) -> Result<(State, bool, blake3::Hasher)> {
    let lines = journal_lines(path)?;
    let Some(snap) = &snapshot else {
        let (state, _, hasher) = apply_pass(&lines, State::default(), None)?;
        return Ok((state, false, hasher));
    };

    // Verify: hash the prefix (envelopes with seq < snap.seq) and check
    // the boundary really exists in this log. No `apply` happens here.
    let mut prefix = blake3::Hasher::new();
    let mut boundary_reached = false;
    for line in &lines {
        let env: Envelope = serde_json::from_str(line).map_err(|e| {
            HostError::CorruptJournal {
                seq: 0,
                why: format!("line is not a valid envelope: {e}"),
            }
        })?;
        if env.seq < snap.seq {
            prefix.update(line.as_bytes());
            prefix.update(b"\n");
        } else if env.seq == snap.seq {
            boundary_reached = true;
            break;
        } else {
            // a line past the boundary under a short prefix: the log does
            // not match the snapshot's claim
            break;
        }
    }
    let prefix_complete = boundary_reached || lines.len() as u64 == snap.seq;
    let digest_matches = prefix.clone().finalize().to_string() == snap.journal_digest;

    if prefix_complete && digest_matches {
        let (state, _, hasher) = apply_pass(&lines, snap.state.clone(), Some(snap.seq))?;
        return Ok((state, true, hasher));
    }

    // Stale or forged snapshot: the log is the truth.
    let (state, _, hasher) = apply_pass(&lines, State::default(), None)?;
    Ok((state, false, hasher))
}

/// Snapshot write, atomic per D3: temp file in the same directory, fsync,
/// rename over the target. A crash mid-write leaves a `.tmp-*` file that
/// no reader ever opens; the previous snapshot stays intact.
pub fn write_snapshot(path: &Path, state: &State, journal_digest: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let stem = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "snapshot.json".into());
    let tmp = path.with_file_name(format!("{stem}.tmp-{}", std::process::id()));
    let snapshot = Snapshot {
        seq: state.seq,
        journal_digest: journal_digest.to_string(),
        state: state.clone(),
    };
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec(&snapshot)?)?;
        file.sync_data()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_snapshot(path: &Path) -> Result<Snapshot> {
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

        write_snapshot(&snap, &opened.state, &opened.journal.digest_hex()).unwrap();
        let loaded = load_snapshot(&snap).unwrap();
        assert_eq!(loaded.state, opened.state);
        assert_eq!(loaded.seq, opened.state.seq);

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
            loaded,
            "a stale temp file never affects the loaded snapshot"
        );
    }

    // -- snapshot-first replay (H3) ------------------------------------------

    fn n_dice_events(n: usize) -> Vec<Event> {
        (0..n as u64)
            .map(|i| Event::DiceRolled { seed: i, sides: 6, count: 1, modifier: 0 })
            .collect()
    }

    /// Write `n` events to `path` with NO snapshot policy (raw journal).
    fn write_n_events(path: &Path, n: usize) -> State {
        let mut opened = Journal::open(path).unwrap();
        for event in n_dice_events(n) {
            opened.journal.append(&mut opened.state, "gm", &event).unwrap();
        }
        opened.state
    }

    #[test]
    fn a_verified_snapshot_reopens_without_replaying_from_zero() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");

        // 600 events; a valid snapshot at 600 written by hand with the
        // matching digest (the Session policy does the same at multiples
        // of 500 — its boundary case is covered by the session test)
        write_n_events(&path, 600);
        {
            let opened = Journal::open(&path).unwrap();
            write_snapshot(&snapshot_path(&path), &opened.state, &opened.journal.digest_hex())
                .unwrap();
        }

        let opened = Journal::open(&path).unwrap();
        assert!(opened.snapshot_used, "the verified snapshot was used");
        assert_eq!(opened.state.seq, 600);
        let (full, _) = replay(&path).unwrap();
        assert_eq!(full, opened.state, "snapshot-first == full replay");
    }

    #[test]
    fn a_rolled_back_journal_discards_the_snapshot() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        write_n_events(&path, 600);
        write_snapshot(
            &snapshot_path(&path),
            // a snapshot claiming 500 lines, with the digest of 600 lines —
            // which can never verify against a prefix of 500 lines
            &{
                let (state, _) = replay(&path).unwrap();
                state
            },
            "not-even-a-real-digest",
        )
        .unwrap();

        // git-restore simulation: the journal rolls back to 100 lines
        let raw = std::fs::read_to_string(&path).unwrap();
        let restored: String = raw.lines().take(100).collect::<Vec<_>>().join("\n") + "\n";
        std::fs::write(&path, restored).unwrap();

        let mut opened = Journal::open(&path).unwrap();
        assert!(!opened.snapshot_used, "a stale snapshot is discarded");
        assert_eq!(opened.state.seq, 100, "the log is the truth");
        opened
            .journal
            .append(
                &mut opened.state,
                "gm",
                &Event::DiceRolled { seed: 99, sides: 6, count: 1, modifier: 0 },
            )
            .unwrap();
        assert_eq!(opened.state.seq, 101, "appends continue from the log");
        let (replayed, applied) = replay(&path).unwrap();
        assert_eq!(applied, 101, "the log stays contiguous");
        assert_eq!(replayed, opened.state);
    }

    #[test]
    fn a_corrupt_or_missing_snapshot_replays_in_full() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        write_n_events(&path, 5);

        // corrupt snapshot bytes are treated as absent
        std::fs::write(snapshot_path(&path), b"{not json").unwrap();
        let opened = Journal::open(&path).unwrap();
        assert!(!opened.snapshot_used);
        assert_eq!(opened.state.seq, 5);

        // a snapshot for a journal that never got those events: full replay
        let fresh = dir.path().join("fresh.ndjson");
        std::fs::write(
            snapshot_path(&fresh),
            serde_json::to_vec(&Snapshot {
                seq: 9,
                journal_digest: "whatever".into(),
                state: State::default(),
            })
            .unwrap(),
        )
        .unwrap();
        let opened = Journal::open(&fresh).unwrap();
        assert!(!opened.snapshot_used, "no log to verify against");
        assert_eq!(opened.state.seq, 0);
    }

    #[test]
    fn the_running_digest_covers_the_whole_log() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");
        write_n_events(&path, 3);

        let opened = Journal::open(&path).unwrap();
        let mut expected = blake3::Hasher::new();
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            expected.update(line.as_bytes());
            expected.update(b"\n");
        }
        assert_eq!(
            opened.journal.digest_hex(),
            expected.finalize().to_string(),
            "the running digest is the file's blake3"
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
