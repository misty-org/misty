//! The queue. It is a table in the app's own database, next to the threads the tickets belong to, and only this program
//! writes it.

use std::path::{Path, PathBuf};

use misty_core::clock::now_ms;
use misty_core::protocol::agent_runs::AgentRun;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde_json::Value;

use super::ticket::{Setup, State, Ticket, Work, WrittenBy};
use super::transcript::with_steps_cut_off;
use crate::host::kept_db::{KeptConnection, KeptDb};

const COLUMNS: &str =
    "id, account, thread, engine, folder, state, why, held, position, written_by, device,
    started_by, parent, work, setup, not_before, created_at, started_at, ended_at";
/// Turns an agent is told about when it comes back to a thread. Older ones it can look up.
const MOST_MISSED: i64 = 200;
/// Over tickets are only needed to refuse the same one twice. Their turns stay in the thread.
const KEEP_OVER_MS: i64 = 30 * 24 * 60 * 60 * 1000;

pub(crate) struct TicketStore {
    path: PathBuf,
    store: KeptDb,
}

/// How a thread's agent goes on: its own session, and how far that session has read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AgentSession {
    pub session_id: String,
    pub folder: String,
    pub seen_at: i64,
}

/// A turn of a thread, as it was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SavedTurn {
    pub id: String,
    pub started_at: i64,
    pub document: String,
}

fn text(error: rusqlite::Error) -> String {
    error.to_string()
}

fn read(row: &Row<'_>) -> rusqlite::Result<Ticket> {
    let json = |at: usize| row.get::<_, String>(at);
    Ok(Ticket {
        id: row.get(0)?,
        account: row.get(1)?,
        thread: row.get(2)?,
        engine: row.get(3)?,
        folder: row.get(4)?,
        state: State::named(&row.get::<_, String>(5)?),
        why: row.get(6)?,
        held: row.get(7)?,
        position: row.get(8)?,
        written_by: serde_json::from_str::<WrittenBy>(&json(9)?).unwrap_or_default(),
        device: row.get(10)?,
        started_by: row.get(11)?,
        parent: row.get(12)?,
        work: serde_json::from_str::<Work>(&json(13)?).unwrap_or_default(),
        setup: serde_json::from_str::<Setup>(&json(14)?).unwrap_or_default(),
        not_before: row.get(15)?,
        created_at: row.get(16)?,
        started_at: row.get(17)?,
        ended_at: row.get(18)?,
    })
}

fn json(shape: &impl serde::Serialize) -> Result<String, String> {
    serde_json::to_string(shape).map_err(|error| error.to_string())
}

impl TicketStore {
    pub(crate) fn at(path: PathBuf) -> Self {
        Self {
            store: KeptDb::at(path.clone()),
            path,
        }
    }

    /// Makes the database when it isn't there yet.
    pub(crate) fn make(path: PathBuf) -> Result<Self, String> {
        let store = Self::at(path);
        store.connect()?;
        Ok(store)
    }

    pub(crate) fn is_at(&self, path: &Path) -> bool {
        self.path == path
    }

    fn connect(&self) -> Result<KeptConnection, String> {
        self.store.connect().map_err(text)
    }

    fn write<T>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>,
    ) -> Result<T, String> {
        let mut db = self.connect()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(text)?;
        let done = work(&tx).map_err(text)?;
        tx.commit().map_err(text)?;
        Ok(done)
    }

    /// Saves a new ticket at the end of the queue, or in front of what its thread still has waiting. The same ID again
    /// is answered with the ticket that is there already.
    pub(crate) fn add(
        &self,
        ticket: &Ticket,
        needs: &[String],
        in_front: bool,
    ) -> Result<(Ticket, bool), String> {
        let (written_by, work, setup) = (
            json(&ticket.written_by)?,
            json(&ticket.work)?,
            json(&ticket.setup)?,
        );
        self.write(|db| {
            if let Some(there) = get(db, &ticket.id)? {
                return Ok((there, false));
            }
            let last: i64 = db.query_row(
                "SELECT COALESCE(MAX(position), 0) FROM tickets",
                [],
                |row| row.get(0),
            )?;
            let first: Option<i64> = db.query_row(
                "SELECT MIN(position) FROM tickets WHERE account = ?1 AND thread = ?2 AND state = 'waiting'",
                params![ticket.account, ticket.thread],
                |row| row.get(0),
            )?;
            let position = match first {
                Some(first) if in_front => first - 1,
                _ => last + 16,
            };
            db.execute(
                &format!(
                    "INSERT INTO tickets ({COLUMNS}) VALUES
                     (?1, ?2, ?3, ?4, ?5, ?6, '', ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, NULL, NULL)"
                ),
                params![
                    ticket.id,
                    ticket.account,
                    ticket.thread,
                    ticket.engine,
                    ticket.folder,
                    State::Waiting.name(),
                    ticket.held,
                    position,
                    written_by,
                    ticket.device,
                    ticket.started_by,
                    ticket.parent,
                    work,
                    setup,
                    ticket.not_before,
                    ticket.created_at,
                ],
            )?;
            for needed in needs {
                db.execute(
                    "INSERT OR IGNORE INTO ticket_needs (ticket, needs) VALUES (?1, ?2)",
                    [&ticket.id, needed],
                )?;
            }
            let mut saved = ticket.clone();
            saved.position = position;
            saved.state = State::Waiting;
            Ok((saved, true))
        })
    }

    pub(crate) fn get(&self, id: &str) -> Result<Option<Ticket>, String> {
        let db = self.connect()?;
        get(&db, id).map_err(text)
    }

    /// Takes the next ticket that may start, for one worker only: the first of a thread nobody works in, once the
    /// tickets it needs are over and its time has come. One that couldn't start keeps its place until it is tried again.
    /// Only what goes on by itself lets others go first.
    pub(crate) fn take_next(
        &self,
        account: &str,
        only_bots: bool,
    ) -> Result<Option<Ticket>, String> {
        self.write(|db| {
            let id: Option<String> = db
                .query_row(
                    "SELECT t.id FROM tickets t
                     WHERE t.account = ?1 AND t.state = 'waiting' AND t.held = '' AND t.not_before <= ?2
                       AND (NOT ?3 OR t.setup ->> '$.job' IS NOT NULL OR t.setup ->> '$.question' IS NOT NULL
                         OR COALESCE(t.setup ->> '$.startedFor.bot', '') <> '')
                       AND NOT EXISTS (
                           SELECT 1 FROM tickets o WHERE o.account = t.account AND o.thread = t.thread
                             AND (o.state IN ('checking', 'sending', 'running', 'needs_you')
                               OR (o.state = 'waiting' AND o.held = '' AND o.not_before > ?2
                                 AND o.position < t.position
                                 AND o.started_by NOT IN ('wake', 'result', 'limit_reset'))))
                       AND NOT EXISTS (
                           SELECT 1 FROM ticket_needs n JOIN tickets d ON d.id = n.needs
                           WHERE n.ticket = t.id AND d.state NOT IN ('done', 'failed', 'stopped', 'unknown'))
                     ORDER BY t.position LIMIT 1",
                    params![account, now_ms(), only_bots],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(id) = id else {
                return Ok(None);
            };
            db.execute(
                "UPDATE tickets SET state = 'checking', why = '' WHERE id = ?1",
                [&id],
            )?;
            get(db, &id)
        })
    }

    /// When the next ticket is due that waits for a time.
    pub(crate) fn next_due(&self, account: &str) -> Result<Option<i64>, String> {
        self.connect()?
            .query_row(
                "SELECT MIN(not_before) FROM tickets
                 WHERE account = ?1 AND state = 'waiting' AND held = '' AND not_before > ?2",
                params![account, now_ms()],
                |row| row.get(0),
            )
            .map_err(text)
    }

    /// Moves a ticket on. One that is over stays as it is, except that background work may set it going again.
    pub(crate) fn set_state(&self, id: &str, state: State, why: &str) -> Result<bool, String> {
        self.write(|db| set_state(db, id, state, why))
    }

    /// Puts a ticket that couldn't start back in the queue, at the same place.
    pub(crate) fn wait_again(
        &self,
        id: &str,
        why: &str,
        held: &str,
        not_before: i64,
    ) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "UPDATE tickets SET state = 'waiting', why = ?2, held = ?3, not_before = ?4, started_at = NULL
                 WHERE id = ?1 AND state IN ('waiting', 'checking', 'sending')",
                params![id, why, held, not_before],
            )
            .map(|_| ())
        })
    }

    /// Lets the held tickets of a thread go on, or holds back what the person and agents of other chats wrote. What its
    /// own agents report comes through.
    pub(crate) fn hold(&self, account: &str, thread: &str, held: &str) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "UPDATE tickets SET held = ?3 WHERE account = ?1 AND thread = ?2 AND state = 'waiting'
                   AND held IN ('', 'paused') AND (?3 = '' OR started_by IN ('person', 'message'))",
                params![account, thread, held],
            )
            .map(|_| ())
        })
    }

    /// Changes a ticket that still waits.
    pub(crate) fn change_waiting(
        &self,
        id: &str,
        change: impl FnOnce(&mut Ticket),
    ) -> Result<Option<Ticket>, String> {
        self.write(|db| {
            let Some(mut ticket) = get(db, id)?.filter(|ticket| ticket.state == State::Waiting)
            else {
                return Ok(None);
            };
            change(&mut ticket);
            let (work, setup) = (
                serde_json::to_string(&ticket.work).unwrap_or_default(),
                serde_json::to_string(&ticket.setup).unwrap_or_default(),
            );
            db.execute(
                "UPDATE tickets SET engine = ?2, folder = ?3, held = ?4, why = ?5, work = ?6, setup = ?7,
                    not_before = ?8 WHERE id = ?1",
                params![
                    ticket.id,
                    ticket.engine,
                    ticket.folder,
                    ticket.held,
                    ticket.why,
                    work,
                    setup,
                    ticket.not_before
                ],
            )?;
            Ok(Some(ticket))
        })
    }

    /// Takes a waiting ticket out of the queue as if it had never been there.
    pub(crate) fn remove_waiting(&self, id: &str) -> Result<bool, String> {
        self.write(|db| {
            db.execute(
                "DELETE FROM tickets WHERE id = ?1 AND state = 'waiting'",
                [id],
            )
            .map(|gone| gone > 0)
        })
    }

    /// Puts a thread's waiting tickets in this order. Ones that aren't named keep theirs, behind.
    pub(crate) fn order(&self, account: &str, thread: &str, ids: &[String]) -> Result<(), String> {
        self.write(|db| {
            let mut waiting: Vec<(String, i64)> = db
                .prepare(
                    "SELECT id, position FROM tickets WHERE account = ?1 AND thread = ?2 AND state = 'waiting'
                     ORDER BY position",
                )?
                .query_map([account, thread], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let places: Vec<i64> = waiting.iter().map(|(_, position)| *position).collect();
            waiting.sort_by_key(|(id, position)| {
                (
                    ids.iter().position(|named| named == id).unwrap_or(ids.len()),
                    *position,
                )
            });
            for ((id, _), position) in waiting.iter().zip(places) {
                db.execute(
                    "UPDATE tickets SET position = ?2 WHERE id = ?1",
                    params![id, position],
                )?;
            }
            Ok(())
        })
    }

    /// Every ticket that isn't over, of one thread or of all.
    pub(crate) fn open(&self, account: &str, thread: Option<&str>) -> Result<Vec<Ticket>, String> {
        let db = self.connect()?;
        let mut read_all = db
            .prepare(&format!(
                "SELECT {COLUMNS} FROM tickets
                 WHERE account = ?1 AND (?2 IS NULL OR thread = ?2)
                   AND state NOT IN ('done', 'failed', 'stopped', 'unknown') ORDER BY position"
            ))
            .map_err(text)?;
        let rows = read_all
            .query_map(params![account, thread], read)
            .map_err(text)?;
        rows.collect::<rusqlite::Result<_>>().map_err(text)
    }

    /// Every ticket of a thread that is still known, oldest first.
    pub(crate) fn of_thread(&self, account: &str, thread: &str) -> Result<Vec<Ticket>, String> {
        let db = self.connect()?;
        let mut read_all = db
            .prepare(&format!(
                "SELECT {COLUMNS} FROM tickets WHERE account = ?1 AND thread = ?2 ORDER BY created_at, position"
            ))
            .map_err(text)?;
        let rows = read_all.query_map([account, thread], read).map_err(text)?;
        rows.collect::<rusqlite::Result<_>>().map_err(text)
    }

    /// The tickets the agents of a thread made, oldest first.
    pub(crate) fn asked_by(&self, account: &str, thread: &str) -> Result<Vec<Ticket>, String> {
        let db = self.connect()?;
        let mut read_all = db.prepare(&asked_by()).map_err(text)?;
        let rows = read_all.query_map([account, thread], read).map_err(text)?;
        rows.collect::<rusqlite::Result<_>>().map_err(text)
    }

    /// What a run of a workflow asked of Bots.
    pub(crate) fn asked_by_workflow(
        &self,
        account: &str,
        run: &str,
    ) -> Result<Vec<Ticket>, String> {
        let db = self.connect()?;
        let mut read_all = db
            .prepare(&format!(
                "SELECT {COLUMNS} FROM tickets WHERE account = ?1 AND started_by = 'workflow'
                   AND json_extract(setup, '$.job.from.workflow') = ?2 ORDER BY created_at, id"
            ))
            .map_err(text)?;
        let rows = read_all.query_map([account, run], read).map_err(text)?;
        rows.collect::<rusqlite::Result<_>>().map_err(text)
    }

    /// When the person last wrote in a thread.
    pub(crate) fn person_wrote_at(&self, account: &str, thread: &str) -> Result<i64, String> {
        self.connect()?
            .query_row(
                "SELECT COALESCE(MAX(created_at), 0) FROM tickets
                 WHERE account = ?1 AND thread = ?2 AND started_by IN ('person', 'workflow')",
                [account, thread],
                |row| row.get(0),
            )
            .map_err(text)
    }

    /// The person changed how a thread's agent works. The next ticket that starts by itself copies the newest one.
    pub(crate) fn keep_settings(
        &self,
        account: &str,
        thread: &str,
        run: &AgentRun,
        request: &Value,
    ) -> Result<(), String> {
        self.write(|db| {
            let changed: Vec<Ticket> = db
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM tickets WHERE account = ?1 AND thread = ?2
                       AND (id = (SELECT id FROM tickets WHERE account = ?1 AND thread = ?2
                                  ORDER BY created_at DESC, id DESC LIMIT 1)
                            OR (state = 'waiting' AND started_by NOT IN ('person', 'workflow', 'ticket')))"
                ))?
                .query_map([account, thread], read)?
                .collect::<rusqlite::Result<_>>()?;
            for mut ticket in changed {
                if ticket.engine != run.engine {
                    continue;
                }
                let text = ticket.work.text.clone();
                let folder = ticket.setup.run.folder.take();
                ticket.setup.run = run.clone();
                ticket.setup.run.folder = ticket.setup.run.folder.take().or(folder);
                ticket.setup.request = super::again(request, &text);
                db.execute(
                    "UPDATE tickets SET setup = ?2 WHERE id = ?1",
                    params![
                        ticket.id,
                        serde_json::to_string(&ticket.setup).unwrap_or_default()
                    ],
                )?;
            }
            Ok(())
        })
    }

    /// The newest ticket of a thread. What starts by itself there uses the same setup.
    pub(crate) fn newest(&self, account: &str, thread: &str) -> Result<Option<Ticket>, String> {
        self.connect()?
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM tickets WHERE account = ?1 AND thread = ?2
                     ORDER BY created_at DESC, position DESC LIMIT 1"
                ),
                [account, thread],
                read,
            )
            .optional()
            .map_err(text)
    }

    /// Tickets that this program was in the middle of when it last ended, or was stopping. What hadn't reached its agent
    /// waits again.
    pub(crate) fn left_open(&self) -> Result<Vec<Ticket>, String> {
        self.write(|db| {
            db.execute(
                "UPDATE tickets SET state = 'waiting' WHERE state = 'checking'",
                [],
            )?;
            let mut read_all = db.prepare(&format!(
                "SELECT {COLUMNS} FROM tickets WHERE state IN ('sending', 'running', 'needs_you')
                   OR (state = 'waiting' AND held = 'stopped')"
            ))?;
            let rows = read_all.query_map([], read)?;
            rows.collect()
        })
    }

    /// Saves the thread's turn together with its ticket's state, so the two never disagree.
    pub(crate) fn save_turn(
        &self,
        ticket: &Ticket,
        state: State,
        why: &str,
        document: &str,
    ) -> Result<(), String> {
        let title = short_title(&ticket.work.shown);
        self.write(|db| {
            set_state(db, &ticket.id, state, why)?;
            queue_after(db, ticket, state)?;
            // A run without a conversation has nothing to be read again, and a shared one is read on the server.
            // A Bot's conversation is kept on the server too.
            if ticket.thread == ticket.id || ticket.is_apart() || ticket.setup.job.is_some() {
                return Ok(());
            }
            let forgotten: Option<bool> = db
                .query_row(
                    "SELECT forgotten FROM conversations WHERE account = ?1 AND id = ?2",
                    [&ticket.account, &ticket.thread],
                    |row| row.get(0),
                )
                .optional()?;
            if forgotten == Some(true) {
                return Ok(());
            }
            // A window names the thread and says where it is listed. This only makes room for the turn until one does.
            db.execute(
                "INSERT OR IGNORE INTO conversations (account, id, workspace_id, engine_id, title, folder)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    ticket.account,
                    ticket.thread,
                    "",
                    ticket.engine,
                    title,
                    ticket.folder
                ],
            )?;
            db.execute(
                "INSERT INTO conversation_turns (account, conversation, id, state, started_at, document)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(account, conversation, id) DO UPDATE SET state = excluded.state,
                    document = excluded.document, change = conversation_turns.change + 1
                 WHERE conversation_turns.document <> excluded.document
                    OR conversation_turns.state <> excluded.state",
                params![
                    ticket.account,
                    ticket.thread,
                    ticket.id,
                    state.of_turn(),
                    ticket.started_at.unwrap_or(ticket.created_at),
                    document
                ],
            )?;
            Ok(())
        })
    }

    /// Changes what a turn that is over says, and nothing about its ticket.
    pub(crate) fn change_document(&self, ticket: &Ticket, document: &str) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "UPDATE conversation_turns SET document = ?4, change = change + 1
                 WHERE account = ?1 AND conversation = ?2 AND id = ?3 AND document <> ?4",
                params![ticket.account, ticket.thread, ticket.id, document],
            )
            .map(|_| ())
        })
    }

    /// Takes back the turn of a ticket that didn't start after all.
    pub(crate) fn unsave_turn(&self, ticket: &Ticket) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "DELETE FROM conversation_turns WHERE account = ?1 AND conversation = ?2 AND id = ?3",
                [&ticket.account, &ticket.thread, &ticket.id],
            )
            .map(|_| ())
        })
    }

    pub(crate) fn document(&self, ticket: &Ticket) -> Result<Option<String>, String> {
        self.connect()?
            .query_row(
                "SELECT document FROM conversation_turns WHERE account = ?1 AND conversation = ?2 AND id = ?3",
                [&ticket.account, &ticket.thread, &ticket.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(text)
    }

    /// The agent that had the thread's last turn.
    pub(crate) fn last_engine(&self, ticket: &Ticket) -> Result<Option<String>, String> {
        let last: Option<Option<String>> = self
            .connect()?
            .query_row(
                "SELECT json_extract(document, '$.run.engine') FROM conversation_turns
                 WHERE account = ?1 AND conversation = ?2 AND id <> ?3 ORDER BY started_at DESC, id DESC LIMIT 1",
                [&ticket.account, &ticket.thread, &ticket.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(text)?;
        Ok(last.flatten().filter(|engine| !engine.is_empty()))
    }

    /// When this agent was last done with a turn of the thread here. 0 when it never was.
    pub(crate) fn last_here(&self, ticket: &Ticket) -> Result<i64, String> {
        self.connect()?
            .query_row(
                "SELECT COALESCE(MAX(ended_at), 0) FROM tickets
                 WHERE account = ?1 AND thread = ?2 AND engine = ?3",
                [&ticket.account, &ticket.thread, &ticket.engine],
                |row| row.get(0),
            )
            .map_err(text)
    }

    /// Remembers how the ticket's program was started, and where it works.
    pub(crate) fn keep_setup(&self, ticket: &Ticket) -> Result<(), String> {
        let setup = json(&ticket.setup)?;
        self.write(|db| {
            db.execute(
                "UPDATE tickets SET setup = ?2, folder = ?3 WHERE id = ?1",
                params![ticket.id, setup, ticket.folder],
            )
            .map(|_| ())
        })
    }

    /// The agent's own session for this thread. It only goes on in the folder it began in.
    pub(crate) fn session(
        &self,
        account: &str,
        thread: &str,
        engine: &str,
    ) -> Result<Option<AgentSession>, String> {
        self.connect()?
            .query_row(
                "SELECT session_id, folder, seen_at FROM engine_sessions
                 WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3",
                [account, thread, engine],
                |row| {
                    Ok(AgentSession {
                        session_id: row.get(0)?,
                        folder: row.get(1)?,
                        seen_at: row.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(text)
    }

    /// Keeps which session of its own the agent works in. A new one has seen nothing of the thread yet.
    pub(crate) fn keep_session(&self, ticket: &Ticket, session_id: &str) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "INSERT INTO engine_sessions
                    (account, conversation_id, engine, session_id, folder, updated_at, seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
                 ON CONFLICT (account, conversation_id, engine) DO UPDATE SET session_id = excluded.session_id,
                    folder = excluded.folder, updated_at = excluded.updated_at",
                params![
                    ticket.account,
                    ticket.thread,
                    ticket.engine,
                    session_id,
                    ticket.folder,
                    now_ms()
                ],
            )
            .map(|_| ())
        })
    }

    /// The agent has this ticket's message now, and with it everything that came before.
    pub(crate) fn has_seen(&self, ticket: &Ticket) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "UPDATE engine_sessions SET seen_at = MAX(seen_at, ?4)
                 WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3",
                params![
                    ticket.account,
                    ticket.thread,
                    ticket.engine,
                    ticket.started_at.unwrap_or(ticket.created_at)
                ],
            )
            .map(|_| ())
        })
    }

    pub(crate) fn forget_session(&self, ticket: &Ticket) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "DELETE FROM engine_sessions WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3",
                [&ticket.account, &ticket.thread, &ticket.engine],
            )
            .map(|_| ())
        })
    }

    /// The thread's turns after a moment, oldest first.
    pub(crate) fn turns_after(
        &self,
        ticket: &Ticket,
        seen_at: i64,
    ) -> Result<Vec<SavedTurn>, String> {
        let db = self.connect()?;
        let mut read_all = db
            .prepare(
                "SELECT id, started_at, document FROM conversation_turns
                 WHERE account = ?1 AND conversation = ?2 AND started_at > ?3 AND id <> ?4
                 ORDER BY started_at DESC, id DESC LIMIT ?5",
            )
            .map_err(text)?;
        let rows = read_all
            .query_map(
                params![
                    ticket.account,
                    ticket.thread,
                    seen_at,
                    ticket.id,
                    MOST_MISSED
                ],
                |row| {
                    Ok(SavedTurn {
                        id: row.get(0)?,
                        started_at: row.get(1)?,
                        document: row.get(2)?,
                    })
                },
            )
            .map_err(text)?;
        let mut turns: Vec<SavedTurn> = rows.collect::<rusqlite::Result<_>>().map_err(text)?;
        turns.reverse();
        Ok(turns)
    }

    /// Ends what still went on in the background of turns that were over when this program last ended. Its agents'
    /// programs are gone with it.
    pub(crate) fn cut_off_steps(&self) -> Result<(), String> {
        self.write(|db| {
            let left: Vec<(String, String, String, String)> = db
                .prepare(
                    r#"SELECT c.account, c.conversation, c.id, c.document
                       FROM tickets t JOIN conversation_turns c
                         ON c.account = t.account AND c.conversation = t.thread AND c.id = t.id
                       WHERE t.state IN ('done', 'failed', 'stopped', 'unknown')
                         AND instr(c.document, '"status":"running"') > 0"#,
                )?
                .query_map([], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            for (account, thread, id, document) in left {
                if let Some(document) = with_steps_cut_off(&document) {
                    db.execute(
                        "UPDATE conversation_turns SET document = ?4, change = change + 1
                         WHERE account = ?1 AND conversation = ?2 AND id = ?3",
                        params![account, thread, id, document],
                    )?;
                }
            }
            Ok(())
        })
    }

    pub(crate) fn tidy_up(&self) -> Result<(), String> {
        self.write(|db| {
            db.execute(
                "DELETE FROM tickets WHERE ended_at < ?1
                   AND state IN ('done', 'failed', 'stopped', 'unknown')",
                [now_ms() - KEEP_OVER_MS],
            )
            .map(|_| ())
        })
    }
}

/// Finds them by `tickets_by_asker`, which has to name the same values.
fn asked_by() -> String {
    format!(
        "SELECT {COLUMNS} FROM tickets
         WHERE account = ?1 AND started_by = 'ticket' AND json_extract(written_by, '$.agent.thread') = ?2
         ORDER BY created_at, id"
    )
}

fn get(db: &Connection, id: &str) -> rusqlite::Result<Option<Ticket>> {
    db.query_row(
        &format!("SELECT {COLUMNS} FROM tickets WHERE id = ?1"),
        [id],
        read,
    )
    .optional()
}

fn set_state(db: &Connection, id: &str, state: State, why: &str) -> rusqlite::Result<bool> {
    let now = now_ms();
    db.execute(
        "UPDATE tickets SET state = ?2, why = ?3,
            started_at = CASE WHEN ?2 IN ('sending', 'running') THEN COALESCE(started_at, ?4) ELSE started_at END,
            ended_at = CASE WHEN ?5 THEN COALESCE(ended_at, ?4) ELSE NULL END
         WHERE id = ?1 AND (state <> ?2 OR why <> ?3)",
        params![id, state.name(), why, now, state.is_over()],
    )
    .map(|changed| changed > 0)
}

/// After a turn that failed, the other messages wait until the person goes on. A stop holds them at once,
/// so one they write right after it isn't held too.
fn queue_after(db: &Connection, ticket: &Ticket, state: State) -> rusqlite::Result<()> {
    let (from, to) = match state {
        State::Failed | State::Unknown => ("", "paused"),
        State::Done if ticket.started_by == "limit_reset" => ("paused", ""),
        _ => return Ok(()),
    };
    db.execute(
        "UPDATE tickets SET held = ?4 WHERE account = ?1 AND thread = ?2 AND state = 'waiting'
           AND started_by IN ('person', 'message') AND held = ?3",
        [&ticket.account, &ticket.thread, from, to],
    )
    .map(|_| ())
}

fn short_title(shown: &str) -> String {
    let line = shown
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("New chat");
    line.chars().take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agents_of_a_thread_are_found_without_reading_every_ticket() {
        let dir = tempfile::tempdir().unwrap();
        let store = TicketStore::make(dir.path().join("app.db")).unwrap();
        let plan: String = store
            .connect()
            .unwrap()
            .query_row(
                &format!("EXPLAIN QUERY PLAN {}", asked_by()),
                ["owner", "one"],
                |row| row.get(3),
            )
            .unwrap();
        assert!(plan.contains("tickets_by_asker"), "{plan}");
    }
}
