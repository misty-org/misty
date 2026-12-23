-- The tables a new misty.db starts with. Later changes go in `MIGRATIONS` in store.rs.

CREATE TABLE secrets (
    profile TEXT NOT NULL,
    service TEXT NOT NULL,
    account TEXT NOT NULL,
    nonce BLOB NOT NULL,
    ciphertext BLOB NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (profile, service, account)
) WITHOUT ROWID;

CREATE TABLE settings_document (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    document TEXT NOT NULL
);

CREATE TABLE settings_state (
    scope TEXT PRIMARY KEY,
    revision INTEGER NOT NULL,
    document TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE shortcut_overrides (
    command_id TEXT PRIMARY KEY,
    primary_binding TEXT,
    alternate_binding TEXT
) WITHOUT ROWID;

CREATE TABLE session (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    document TEXT NOT NULL
);

CREATE TABLE local_agent_scopes (
    id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL,
    display_name TEXT NOT NULL,
    local_path TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS layout (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    version INTEGER NOT NULL
);

CREATE TABLE agent_chats (
    account TEXT NOT NULL,
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    document TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account, kind, id)
) WITHOUT ROWID;

CREATE TABLE agent_tool_journal (
    run_id TEXT NOT NULL,
    call_id TEXT NOT NULL,
    name TEXT NOT NULL,
    outcome TEXT,
    updated_at INTEGER NOT NULL,
    account TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (run_id, call_id)
) WITHOUT ROWID;

CREATE TABLE agent_run_taint (
    run_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (run_id, kind)
) WITHOUT ROWID;

CREATE TABLE engine_sessions (
    account TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    engine TEXT NOT NULL,
    session_id TEXT NOT NULL,
    folder TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account, conversation_id, engine)
) WITHOUT ROWID;

CREATE TABLE agent_run_ledger (
    run_id TEXT PRIMARY KEY,
    account TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    engine TEXT NOT NULL,
    mode TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    state TEXT NOT NULL,
    tools INTEGER NOT NULL DEFAULT 0,
    files TEXT NOT NULL DEFAULT '[]',
    agent_id TEXT NOT NULL DEFAULT '',
    usage_profile TEXT,
    usage_space TEXT,
    usage_model TEXT,
    usage_snapshot TEXT
) WITHOUT ROWID;
CREATE INDEX agent_run_ledger_chat ON agent_run_ledger(account, conversation_id, started_at);
CREATE INDEX agent_run_usage ON agent_run_ledger(account, usage_profile, usage_space, started_at DESC) WHERE usage_snapshot IS NOT NULL;

CREATE TABLE agent_run_steps (
    run_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    account TEXT NOT NULL,
    call_id TEXT NOT NULL,
    at INTEGER NOT NULL,
    tool TEXT NOT NULL,
    target TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    nested INTEGER NOT NULL DEFAULT 0,
    picture TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (run_id, seq)
) WITHOUT ROWID;
CREATE INDEX agent_run_steps_call ON agent_run_steps(run_id, call_id);
CREATE INDEX agent_run_steps_account ON agent_run_steps(account, at);

CREATE TABLE agent_run_parents (
    run_id TEXT PRIMARY KEY,
    parent_run_id TEXT NOT NULL,
    at INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE project_folders (
    account TEXT NOT NULL,
    path TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    PRIMARY KEY (account, path)
) WITHOUT ROWID;

CREATE TABLE agent_browser_log (
    run_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    account TEXT NOT NULL,
    call_id TEXT NOT NULL,
    at INTEGER NOT NULL,
    scope_id TEXT NOT NULL DEFAULT '',
    operation TEXT NOT NULL,
    target TEXT NOT NULL DEFAULT '',
    url TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL DEFAULT '',
    verdict TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL,
    error TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    duration_ms INTEGER NOT NULL DEFAULT 0,
    nested INTEGER NOT NULL DEFAULT 0,
    picture TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (run_id, seq)
) WITHOUT ROWID;
CREATE INDEX agent_browser_log_call ON agent_browser_log(run_id, call_id);
CREATE INDEX agent_browser_log_account ON agent_browser_log(account, at);

CREATE TABLE agent_chat_messages (
    account TEXT NOT NULL,
    conversation TEXT NOT NULL,
    seq INTEGER NOT NULL,
    id TEXT NOT NULL,
    document TEXT NOT NULL,
    PRIMARY KEY (account, conversation, seq),
    UNIQUE (account, conversation, id)
) WITHOUT ROWID;
CREATE INDEX agent_chat_messages_window ON agent_chat_messages (account, conversation, seq DESC);

CREATE VIRTUAL TABLE chat_recall USING fts5( text, account UNINDEXED, agent_id UNINDEXED, conversation UNINDEXED, role UNINDEXED, at UNINDEXED, message UNINDEXED, tokenize = 'trigram' );

CREATE TABLE chat_recall_seen (
    account TEXT NOT NULL,
    conversation TEXT NOT NULL,
    message TEXT NOT NULL,
    recall_rowid INTEGER NOT NULL,
    PRIMARY KEY (account, conversation, message)
) WITHOUT ROWID;

CREATE TABLE files_agent_trash (
    id INTEGER PRIMARY KEY,
    original_path TEXT NOT NULL,
    holding_path TEXT,
    agent_id TEXT NOT NULL,
    chat_id TEXT,
    trashed_at INTEGER NOT NULL,
    space_id TEXT,
    drive_item_id TEXT
);
CREATE INDEX files_agent_trash_drive ON files_agent_trash (space_id, drive_item_id);

CREATE TABLE files_trash_ledger (
    id TEXT PRIMARY KEY,
    original_path TEXT NOT NULL,
    trashed_path TEXT NOT NULL,
    trashed_at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    size INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE agent_file_grants (
    id TEXT PRIMARY KEY,
    agent_id TEXT NOT NULL,
    root TEXT NOT NULL,
    caps TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    revoked_at INTEGER
) WITHOUT ROWID;
CREATE INDEX agent_file_grants_agent ON agent_file_grants (agent_id, revoked_at);

CREATE TABLE agent_file_audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    agent_id TEXT NOT NULL,
    chat_id TEXT NOT NULL DEFAULT '',
    grant_id TEXT,
    op TEXT NOT NULL,
    path TEXT NOT NULL,
    result TEXT NOT NULL,
    reason TEXT,
    content_hash TEXT,
    replaced TEXT,
    bytes INTEGER
);
CREATE INDEX agent_file_audit_path ON agent_file_audit (path, at DESC);
CREATE INDEX agent_file_audit_agent ON agent_file_audit (agent_id, at DESC);

CREATE TABLE chat_outputs (
    account TEXT NOT NULL,
    conversation TEXT NOT NULL,
    path TEXT NOT NULL,
    space_id TEXT NOT NULL,
    artifact_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    PRIMARY KEY (account, conversation, path)
) WITHOUT ROWID;

CREATE TABLE chat_side_chats (
    thread TEXT PRIMARY KEY,
    parent TEXT NOT NULL
) WITHOUT ROWID;
CREATE INDEX chat_side_chats_parent ON chat_side_chats (parent);

CREATE TABLE repository_clones (
    account TEXT NOT NULL,
    remote_key TEXT NOT NULL,
    path TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (account, remote_key)
) WITHOUT ROWID;

CREATE TABLE repository_worktrees (
    account TEXT NOT NULL,
    thread TEXT NOT NULL,
    remote_key TEXT NOT NULL,
    clone TEXT NOT NULL,
    admin TEXT NOT NULL,
    folder TEXT NOT NULL,
    base TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (account, thread)
) WITHOUT ROWID;

CREATE TABLE web_history (
    store TEXT NOT NULL,
    url TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    visits INTEGER NOT NULL DEFAULT 0,
    typed INTEGER NOT NULL DEFAULT 0,
    last_visit INTEGER NOT NULL,
    PRIMARY KEY (store, url)
) WITHOUT ROWID;
CREATE INDEX web_history_recent ON web_history (store, last_visit);

CREATE TABLE agent_signins (
    store TEXT NOT NULL,
    site TEXT NOT NULL,
    PRIMARY KEY (store, site)
) WITHOUT ROWID;

CREATE TABLE agent_sessions (
    session_id TEXT PRIMARY KEY,
    account TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    checkout_id TEXT NOT NULL,
    active_device_id TEXT NOT NULL,
    owner_lease_epoch INTEGER NOT NULL DEFAULT 1,
    agent_name TEXT NOT NULL,
    provider TEXT NOT NULL,
    model TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'idle',
    status_detail TEXT NOT NULL DEFAULT '',
    linked_task_id TEXT,
    linked_space_id TEXT,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    last_activity_at INTEGER NOT NULL
) WITHOUT ROWID;
CREATE INDEX agent_sessions_account ON agent_sessions (account, archived, last_activity_at DESC);

CREATE TABLE thread_turns (
    session_id TEXT NOT NULL,
    turn_seq INTEGER NOT NULL,
    user_prompt TEXT NOT NULL,
    assistant_reply TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    PRIMARY KEY (session_id, turn_seq)
) WITHOUT ROWID;

CREATE TABLE bots (
    bot_id TEXT PRIMARY KEY,
    account TEXT NOT NULL,
    name TEXT NOT NULL,
    avatar TEXT,
    device_id TEXT NOT NULL,
    device_name TEXT NOT NULL DEFAULT '',
    location_override TEXT,
    provider TEXT NOT NULL,
    model TEXT NOT NULL DEFAULT '',
    instructions TEXT NOT NULL DEFAULT '',
    session_id TEXT NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) WITHOUT ROWID;
CREATE INDEX bots_account_updated ON bots (account, archived, updated_at DESC);
