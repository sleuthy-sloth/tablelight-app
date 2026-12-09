//! The single writer (H3): one `Session` owns the journal and the state.
//!
//! The pre-wave-1 write path re-opened and replayed the journal on every
//! append. `Session` replays once at open, then owns the state: appends
//! advance it in memory and fsync the line before returning (ADR 0009).
//! Writers serialise through one `Mutex<Session>` — see the concurrency
//! test — so sequence numbers stay unique and contiguous by construction.
//!
//! External changes: if the journal file's mtime changed since the last
//! write (e.g. a git restore of the demo vault), the session re-opens and
//! re-replays before appending, so an externally rolled-back journal can
//! never receive a sequence number that jumps. This is a dev-harness
//! stepping stone: wave 2's snapshot model makes memory authoritative and
//! removes the question entirely.

use crate::{journal::Journal, Result};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use vtt_core::{Event, State};

#[derive(Debug)]
pub struct Session {
    journal: Journal,
    state: State,
    last_mtime: Option<SystemTime>,
}

/// What `Session::open` found. `recovered_backup` mirrors `Journal::open`:
/// set when a torn final line was repaired, and reported once, plainly.
/// `snapshot_used` says the state came from a verified snapshot — logged
/// at boot so the GM knows the difference.
#[derive(Debug)]
pub struct SessionOpened {
    pub session: Session,
    pub recovered_backup: Option<PathBuf>,
    pub snapshot_used: bool,
}

/// Snapshot policy (H3): every 500th event writes an atomic snapshot
/// beside the journal. The journal is never truncated — rewind-to-seq
/// stays possible and the snapshot is always rebuildable.
pub const SNAPSHOT_EVERY: u64 = 500;

impl Session {
    pub fn open(path: &Path) -> Result<SessionOpened> {
        let opened = Journal::open(path)?;
        let last_mtime = mtime_of(path);
        Ok(SessionOpened {
            session: Session {
                journal: opened.journal,
                state: opened.state,
                last_mtime,
            },
            recovered_backup: opened.recovered_backup,
            snapshot_used: opened.snapshot_used,
        })
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn journal_path(&self) -> &Path {
        self.journal.path()
    }

    /// Applies then appends; the event is durable (fsynced) before this
    /// returns (ADR 0009). Resyncs from disk first when the file changed
    /// outside this process, and snapshots every SNAPSHOT_EVERY events.
    pub fn append(&mut self, author: &str, event: &Event) -> Result<u64> {
        self.resync_if_externally_changed()?;
        let seq = self.journal.append(&mut self.state, author, event)?;
        self.last_mtime = mtime_of(self.journal.path());
        if self.state.seq % SNAPSHOT_EVERY == 0 {
            // The event is already durable; a failed snapshot only costs
            // speed, never data. Warn and keep going.
            if let Err(e) = crate::journal::write_snapshot(
                &crate::journal::snapshot_path(self.journal.path()),
                &self.state,
                &self.journal.digest_hex(),
            ) {
                eprintln!("snapshot write failed (continuing): {e}");
            }
        }
        Ok(seq)
    }

    /// Re-reads the journal from disk if its mtime changed since the last
    /// write or refresh (e.g. a git restore of the demo vault). One stat
    /// on the common path; exposed so memory-backed readers stay honest
    /// without replaying.
    pub fn refresh_if_externally_changed(&mut self) -> Result<()> {
        self.resync_if_externally_changed()
    }

    /// Cheap on the common path (one stat, one compare). Fires on external
    /// writes — including ones inside the same timestamp slot, which is a
    /// dev-harness risk we accept until wave 2 removes the question.
    fn resync_if_externally_changed(&mut self) -> Result<()> {
        let Some(mtime) = mtime_of(self.journal.path()) else {
            return Ok(());
        };
        if Some(mtime) == self.last_mtime {
            return Ok(());
        }
        let opened = Journal::open(self.journal.path())?;
        self.journal = opened.journal;
        self.state = opened.state;
        self.last_mtime = Some(mtime);
        Ok(())
    }
}

fn mtime_of(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;

    fn demo_event(i: u64) -> Event {
        Event::DiceRolled {
            seed: 1000 + i,
            sides: 6,
            count: 1,
            modifier: 0,
        }
    }

    #[test]
    fn session_appends_and_tracks_state_without_replaying_per_write() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");

        let opened = Session::open(&path).unwrap();
        assert!(opened.recovered_backup.is_none());
        let mut session = opened.session;
        for i in 0..3u64 {
            session.append("gm", &demo_event(i)).unwrap();
        }
        assert_eq!(session.state().seq, 3);
        assert_eq!(session.journal_path(), path);

        let (replayed, applied) = crate::journal::replay(&path).unwrap();
        assert_eq!(applied, 3);
        assert_eq!(replayed, *session.state(), "memory and disk agree");
    }

    #[test]
    fn session_resyncs_after_an_external_journal_replace() {
        // git-restore simulation: the demo journal is replaced on disk
        // while the session holds its state in memory. The next append
        // must not write a seq that jumps the gap.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");

        let mut session = Session::open(&path).unwrap().session;
        for i in 0..3u64 {
            session.append("gm", &demo_event(i)).unwrap();
        }
        assert_eq!(session.state().seq, 3);

        // roll the file back to just the first event
        let raw = std::fs::read_to_string(&path).unwrap();
        let restored: String = raw.lines().take(1).collect::<Vec<_>>().join("\n") + "\n";
        std::fs::write(&path, restored).unwrap();

        session.append("gm", &demo_event(99)).unwrap();
        assert_eq!(
            session.state().seq,
            2,
            "the append continues from the externally restored state"
        );
        let (replayed, applied) = crate::journal::replay(&path).unwrap();
        assert_eq!(applied, 2, "the log is contiguous after the resync");
        assert_eq!(replayed, *session.state());
    }

    #[test]
    fn the_session_snapshots_every_500_events_and_reopens_from_it() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");

        let mut session = Session::open(&path).unwrap().session;
        assert!(
            !std::fs::exists(crate::journal::snapshot_path(&path)).unwrap(),
            "no snapshot before the first boundary"
        );
        for i in 0..500u64 {
            session.append("gm", &demo_event(i)).unwrap();
        }
        let snap_path = crate::journal::snapshot_path(&path);
        assert!(snap_path.exists(), "the 500th event wrote a snapshot");
        let snap = crate::journal::load_snapshot(&snap_path).unwrap();
        assert_eq!(snap.seq, 500);

        // 250 more appends: no new snapshot (policy fires only on the
        // boundary), then reopen — the snapshot carries the open
        for i in 500..750u64 {
            session.append("gm", &demo_event(i)).unwrap();
        }
        assert_eq!(snap, crate::journal::load_snapshot(&snap_path).unwrap());
        drop(session);

        let opened = Session::open(&path).unwrap();
        assert!(opened.snapshot_used, "the verified snapshot carries the open");
        assert_eq!(opened.session.state().seq, 750);
        let (replayed, applied) = crate::journal::replay(&path).unwrap();
        assert_eq!(applied, 750, "the journal is untouched by snapshots");
        assert_eq!(replayed, *opened.session.state());
    }

    #[test]
    fn concurrent_writers_through_one_session_stay_contiguous() {
        // moved from the harness: this is the property the single writer
        // exists to guarantee, tested against the real type.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.ndjson");

        let opened = Session::open(&path).unwrap();
        let session = Arc::new(Mutex::new(opened.session));
        let mut handles = Vec::new();
        for thread in 0..8u64 {
            let session = Arc::clone(&session);
            handles.push(std::thread::spawn(move || {
                for i in 0..10u64 {
                    let mut guard = session.lock().unwrap();
                    guard
                        .append(
                            "gm",
                            &Event::DiceRolled {
                                seed: thread * 1000 + i,
                                sides: 6,
                                count: 1,
                                modifier: 0,
                            },
                        )
                        .unwrap_or_else(|e| panic!("thread {thread} event {i}: {e}"));
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }

        let (state, applied) = crate::journal::replay(&path).unwrap();
        assert_eq!(applied, 80, "every concurrent write landed exactly once");
        assert_eq!(state.seq, 80, "sequence numbers are contiguous and unique");
        assert_eq!(state.rolls.len(), 80);
    }
}
