-- Conversations this computer runs. change goes up with every save, and sent is the change the server has.
CREATE TABLE conversations (
    account TEXT NOT NULL,
    id TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    engine_id TEXT NOT NULL,
    title TEXT NOT NULL,
    folder TEXT NOT NULL DEFAULT '',
    revision INTEGER NOT NULL DEFAULT 0,
    sent_as TEXT NOT NULL DEFAULT '',
    forgotten INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account, id)
) WITHOUT ROWID;

CREATE TABLE conversation_turns (
    account TEXT NOT NULL,
    conversation TEXT NOT NULL,
    id TEXT NOT NULL,
    state TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    document TEXT NOT NULL,
    change INTEGER NOT NULL DEFAULT 1,
    sent INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account, conversation, id),
    FOREIGN KEY (account, conversation) REFERENCES conversations(account, id) ON DELETE CASCADE ON UPDATE CASCADE
) WITHOUT ROWID;
CREATE INDEX conversation_turns_page ON conversation_turns (account, conversation, started_at DESC, id DESC);
CREATE INDEX conversation_turns_unsent ON conversation_turns (account, started_at) WHERE sent < change;
