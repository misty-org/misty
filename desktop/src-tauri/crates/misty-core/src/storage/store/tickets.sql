-- 83: One ticket for each piece of work an agent does in a thread on this computer. The queue is this table: a ticket is
-- saved here before anything else happens to it. Its ID is the ID of the turn it makes in `conversation_turns`.
CREATE TABLE tickets (
    id TEXT PRIMARY KEY,
    account TEXT NOT NULL,
    thread TEXT NOT NULL,
    engine TEXT NOT NULL,
    folder TEXT NOT NULL DEFAULT '',
    -- waiting, checking, sending, running, needs_you, done, failed, stopped or unknown.
    state TEXT NOT NULL,
    why TEXT NOT NULL DEFAULT '',
    -- What a waiting ticket waits for besides its turn: '', 'paused' or 'setup'.
    held TEXT NOT NULL DEFAULT '',
    position INTEGER NOT NULL,
    -- Who wrote it and what started it, as this computer saw it.
    written_by TEXT NOT NULL,
    device TEXT NOT NULL DEFAULT '',
    started_by TEXT NOT NULL DEFAULT '',
    parent TEXT NOT NULL DEFAULT '',
    work TEXT NOT NULL,
    setup TEXT NOT NULL,
    not_before INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    ended_at INTEGER
) WITHOUT ROWID;
CREATE INDEX tickets_by_thread ON tickets (account, thread, position);
CREATE INDEX tickets_open ON tickets (state) WHERE state NOT IN ('done', 'failed', 'stopped', 'unknown');

-- Tickets that have to be over before another one starts.
CREATE TABLE ticket_needs (
    ticket TEXT NOT NULL REFERENCES tickets (id) ON DELETE CASCADE,
    needs TEXT NOT NULL,
    PRIMARY KEY (ticket, needs)
) WITHOUT ROWID;

-- When the newest turn began that this agent's own session holds. Later turns are the ones it missed.
ALTER TABLE engine_sessions ADD COLUMN seen_at INTEGER NOT NULL DEFAULT 0;
UPDATE engine_sessions SET seen_at = COALESCE((
    SELECT MAX(started_at) FROM conversation_turns
    WHERE account = engine_sessions.account AND conversation = engine_sessions.conversation_id
), 0);
