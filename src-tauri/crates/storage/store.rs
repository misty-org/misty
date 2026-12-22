use ::files::fs;
use rusqlite::{Connection, TransactionBehavior};
use std::path::{Path, PathBuf};

const MIGRATIONS: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS secrets (
         profile TEXT NOT NULL,
         service TEXT NOT NULL,
         account TEXT NOT NULL,
         nonce BLOB NOT NULL,
         ciphertext BLOB NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (profile, service, account)
     ) WITHOUT ROWID;",
    "CREATE TABLE settings_document (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         document TEXT NOT NULL
     );
     CREATE TABLE settings_state (
         scope TEXT PRIMARY KEY,
         revision INTEGER NOT NULL,
         document TEXT NOT NULL
     ) WITHOUT ROWID;",
    "CREATE TABLE legacy_imports (name TEXT PRIMARY KEY) WITHOUT ROWID;
     CREATE TABLE navigation_names (
         account TEXT NOT NULL,
         key TEXT NOT NULL,
         name TEXT NOT NULL,
         PRIMARY KEY (account, key)
     ) WITHOUT ROWID;",
    "CREATE TABLE shortcut_overrides (
         command_id TEXT PRIMARY KEY,
         primary_binding TEXT,
         alternate_binding TEXT
     ) WITHOUT ROWID;",
    "CREATE TABLE session (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         document TEXT NOT NULL
     );",
    "CREATE TABLE device_trust (
         key TEXT PRIMARY KEY,
         document TEXT NOT NULL
     ) WITHOUT ROWID;",
    "CREATE TABLE kura_approvals (hash TEXT PRIMARY KEY) WITHOUT ROWID;",
    "CREATE TABLE site_permissions (
         profile TEXT NOT NULL,
         origin TEXT NOT NULL,
         permissions TEXT NOT NULL,
         PRIMARY KEY (profile, origin)
     ) WITHOUT ROWID;",
    "CREATE TABLE local_agent_settings (
         key TEXT PRIMARY KEY,
         value TEXT NOT NULL
     );
     CREATE TABLE local_agent_scopes (
         id TEXT PRIMARY KEY,
         device_id TEXT NOT NULL,
         display_name TEXT NOT NULL,
         local_path TEXT NOT NULL UNIQUE,
         created_at TEXT NOT NULL,
         access TEXT NOT NULL DEFAULT 'read',
         allow_installs INTEGER NOT NULL DEFAULT 0,
         allow_push INTEGER NOT NULL DEFAULT 0,
         allow_push_default INTEGER NOT NULL DEFAULT 0
     );",
    "CREATE TABLE downloads (
         id TEXT PRIMARY KEY,
         url TEXT NOT NULL,
         path TEXT NOT NULL,
         state TEXT NOT NULL,
         error TEXT,
         received INTEGER NOT NULL DEFAULT 0,
         total INTEGER NOT NULL DEFAULT -1,
         started_at INTEGER NOT NULL,
         finished_at INTEGER
     );
     CREATE INDEX downloads_started ON downloads(started_at);
     CREATE TABLE visits (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         profile_id TEXT NOT NULL,
         url TEXT NOT NULL,
         title TEXT NOT NULL DEFAULT '',
         visited_at INTEGER NOT NULL,
         typed INTEGER NOT NULL DEFAULT 0,
         origin TEXT NOT NULL DEFAULT '',
         changed INTEGER NOT NULL DEFAULT 1
     );
     CREATE INDEX visits_profile_time ON visits(profile_id, visited_at);
     CREATE INDEX visits_profile_url ON visits(profile_id, url);
     CREATE INDEX visits_sync ON visits(profile_id, origin, visited_at);
     CREATE TABLE history_dirty (
         origin TEXT NOT NULL,
         hour INTEGER NOT NULL,
         PRIMARY KEY (origin, hour)
     );",
    "CREATE TABLE extension_journal (
         account TEXT NOT NULL,
         installation TEXT NOT NULL,
         sealed BLOB NOT NULL,
         PRIMARY KEY (account, installation)
     ) WITHOUT ROWID;
     CREATE TABLE extension_removals (
         account TEXT NOT NULL,
         generation TEXT NOT NULL,
         installation TEXT NOT NULL,
         PRIMARY KEY (account, generation)
     ) WITHOUT ROWID;",
    "CREATE TABLE explorer_library (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         document TEXT NOT NULL
     );",
    "CREATE TABLE IF NOT EXISTS layout (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         version INTEGER NOT NULL
     );",
    "CREATE TABLE IF NOT EXISTS agent_file_grants (
         id TEXT PRIMARY KEY,
         document TEXT NOT NULL
     );
     CREATE TABLE IF NOT EXISTS agent_file_manifests (
         id TEXT PRIMARY KEY,
         document TEXT NOT NULL,
         saved_at INTEGER NOT NULL
     );",
    "ALTER TABLE local_agent_scopes ADD COLUMN grants_migrated INTEGER NOT NULL DEFAULT 0;",
    "CREATE TABLE agent_chats (
         account TEXT NOT NULL,
         kind TEXT NOT NULL,
         id TEXT NOT NULL,
         document TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, kind, id)
     ) WITHOUT ROWID;",
    "DROP TABLE history_dirty;
     CREATE TABLE history_dirty (
         profile_id TEXT NOT NULL,
         origin TEXT NOT NULL,
         hour INTEGER NOT NULL,
         marked_at INTEGER NOT NULL,
         PRIMARY KEY (profile_id, origin, hour)
     );",
    "INSERT OR IGNORE INTO settings_state (scope, revision, document)
         SELECT 'device:id', 1, json_quote(value) FROM local_agent_settings WHERE key = 'device_id';
     INSERT OR IGNORE INTO settings_state (scope, revision, document)
         SELECT name, 1, 'true' FROM legacy_imports WHERE name LIKE 'profile-collections:%';
     DROP TABLE local_agent_settings;
     DROP TABLE agent_chats;
     DROP TABLE agent_file_grants;
     DROP TABLE agent_file_manifests;
     DROP TABLE explorer_library;
     DROP TABLE kura_approvals;
     DROP TABLE legacy_imports;
     ALTER TABLE local_agent_scopes DROP COLUMN allow_installs;
     ALTER TABLE local_agent_scopes DROP COLUMN allow_push;
     ALTER TABLE local_agent_scopes DROP COLUMN allow_push_default;
     ALTER TABLE local_agent_scopes DROP COLUMN grants_migrated;",
    "DELETE FROM local_agent_scopes WHERE access = 'write';
     ALTER TABLE local_agent_scopes DROP COLUMN access;",
    "UPDATE settings_document
     SET document = json_remove(document, '$.agent.coding_default_tool',
         '$.agent.coding_fallback_tool', '$.agent.coding_usage_cap')
     WHERE CASE WHEN json_valid(document) THEN coalesce(
         json_type(document, '$.agent.coding_default_tool'),
         json_type(document, '$.agent.coding_fallback_tool'),
         json_type(document, '$.agent.coding_usage_cap')) IS NOT NULL ELSE 0 END;
     UPDATE settings_state
     SET revision = revision + 1, document = json_remove(document,
         '$.values.\"agents.coding_default_tool\"', '$.values.\"agents.coding_fallback_tool\"',
         '$.values.\"agents.coding_usage_cap\"', '$.agent.coding_default_tool',
         '$.agent.coding_fallback_tool', '$.agent.coding_usage_cap')
     WHERE CASE WHEN json_valid(document) THEN coalesce(
         json_type(document, '$.values.\"agents.coding_default_tool\"'),
         json_type(document, '$.values.\"agents.coding_fallback_tool\"'),
         json_type(document, '$.values.\"agents.coding_usage_cap\"'),
         json_type(document, '$.agent.coding_default_tool'),
         json_type(document, '$.agent.coding_fallback_tool'),
         json_type(document, '$.agent.coding_usage_cap')) IS NOT NULL ELSE 0 END;",
    "CREATE TABLE extension_approvals (
         scope TEXT NOT NULL,
         extension TEXT NOT NULL,
         permissions TEXT NOT NULL,
         hosts TEXT NOT NULL,
         PRIMARY KEY (scope, extension)
     ) WITHOUT ROWID;",
    "CREATE TABLE agent_chats (
         account TEXT NOT NULL,
         kind TEXT NOT NULL,
         id TEXT NOT NULL,
         document TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, kind, id)
     ) WITHOUT ROWID;",
    "CREATE TABLE agent_tool_journal (
         run_id TEXT NOT NULL,
         call_id TEXT NOT NULL,
         name TEXT NOT NULL,
         outcome TEXT,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (run_id, call_id)
     ) WITHOUT ROWID;",
    "CREATE TABLE memory_events (
         account TEXT NOT NULL,
         id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         kind TEXT NOT NULL,
         device_id TEXT NOT NULL DEFAULT '',
         url TEXT NOT NULL DEFAULT '',
         site TEXT NOT NULL DEFAULT '',
         title TEXT NOT NULL DEFAULT '',
         simhash TEXT NOT NULL DEFAULT '',
         same_as TEXT,
         ref_id TEXT NOT NULL DEFAULT '',
         dwell_ms INTEGER NOT NULL DEFAULT 0,
         occurred_at INTEGER NOT NULL,
         app TEXT NOT NULL DEFAULT '',
         window_title TEXT NOT NULL DEFAULT '',
         session_id TEXT NOT NULL DEFAULT '',
         indexed INTEGER NOT NULL DEFAULT 0,
         updated_at INTEGER NOT NULL,
         sent INTEGER NOT NULL DEFAULT 0,
         changed INTEGER NOT NULL DEFAULT 1,
         body TEXT NOT NULL DEFAULT '',
         PRIMARY KEY (account, id)
     );
     CREATE INDEX memory_events_time ON memory_events(account, space_id, occurred_at);
     CREATE INDEX memory_events_url ON memory_events(account, space_id, url, occurred_at)
         WHERE same_as IS NULL AND simhash <> '';
     CREATE INDEX memory_events_same_as ON memory_events(account, same_as) WHERE same_as IS NOT NULL;
     CREATE INDEX memory_events_changed ON memory_events(account) WHERE changed = 1;
     CREATE TABLE memory_facts (
         account TEXT NOT NULL,
         id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         agent_id TEXT NOT NULL DEFAULT '',
         memory_key TEXT NOT NULL,
         kind TEXT NOT NULL,
         content TEXT NOT NULL,
         reason TEXT NOT NULL DEFAULT '',
         source_conversation_id TEXT NOT NULL DEFAULT '',
         source_invocation_id TEXT NOT NULL DEFAULT '',
         last_used_at INTEGER,
         created_at INTEGER NOT NULL,
         updated_at INTEGER NOT NULL,
         sent INTEGER NOT NULL DEFAULT 0,
         changed INTEGER NOT NULL DEFAULT 1,
         PRIMARY KEY (account, id),
         UNIQUE (account, space_id, agent_id, memory_key)
     );
     CREATE INDEX memory_facts_changed ON memory_facts(account) WHERE changed = 1;
     CREATE TABLE memory_summaries (
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         surface_id TEXT NOT NULL,
         title TEXT NOT NULL DEFAULT '',
         text TEXT NOT NULL,
         outline TEXT,
         updated_at INTEGER NOT NULL,
         sent INTEGER NOT NULL DEFAULT 0,
         changed INTEGER NOT NULL DEFAULT 1,
         PRIMARY KEY (account, space_id, surface_id)
     );
     CREATE TABLE memory_chunks (
         id INTEGER PRIMARY KEY,
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         branch TEXT NOT NULL,
         record_id TEXT NOT NULL,
         content_hash TEXT NOT NULL,
         embedded INTEGER NOT NULL DEFAULT 0,
         attempts INTEGER NOT NULL DEFAULT 0,
         lease_until INTEGER,
         due_at INTEGER NOT NULL,
         backfill INTEGER NOT NULL DEFAULT 0,
         text TEXT NOT NULL,
         UNIQUE (account, space_id, branch, record_id)
     );
     CREATE INDEX memory_chunks_pending ON memory_chunks(account, due_at) WHERE embedded = 0;
     CREATE INDEX memory_chunks_same_text ON memory_chunks(account, space_id, content_hash)
         WHERE embedded = 1;
     CREATE TABLE memory_vectors (
         chunk_id INTEGER PRIMARY KEY REFERENCES memory_chunks(id) ON DELETE CASCADE,
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         branch TEXT NOT NULL,
         model TEXT NOT NULL,
         embedding BLOB NOT NULL
     );
     CREATE INDEX memory_vectors_scope ON memory_vectors(account, space_id, model);
     CREATE TABLE memory_deleted (
         account TEXT NOT NULL,
         record_id TEXT NOT NULL,
         deleted_at INTEGER NOT NULL,
         PRIMARY KEY (account, record_id)
     ) WITHOUT ROWID;",
    "ALTER TABLE agent_tool_journal ADD COLUMN account TEXT NOT NULL DEFAULT '';
     CREATE TABLE agent_run_taint (
         run_id TEXT NOT NULL,
         kind TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (run_id, kind)
     ) WITHOUT ROWID;",
    "CREATE TABLE space_folders (
         account TEXT NOT NULL,
         space TEXT NOT NULL,
         path TEXT NOT NULL,
         added_at INTEGER NOT NULL,
         PRIMARY KEY (account, space, path)
     ) WITHOUT ROWID;
     CREATE TABLE engine_sessions (
         account TEXT NOT NULL,
         conversation_id TEXT NOT NULL,
         engine TEXT NOT NULL,
         session_id TEXT NOT NULL,
         folder TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, conversation_id, engine)
     ) WITHOUT ROWID;",
    "CREATE TABLE space_connections (
         id TEXT PRIMARY KEY,
         account TEXT NOT NULL,
         space TEXT NOT NULL,
         name TEXT NOT NULL,
         token_hash TEXT NOT NULL UNIQUE,
         created_at INTEGER NOT NULL
     ) WITHOUT ROWID;",
    "CREATE TABLE multirun_worktrees (
         account TEXT NOT NULL,
         multirun TEXT NOT NULL,
         lane INTEGER NOT NULL,
         space TEXT NOT NULL,
         folder TEXT NOT NULL,
         path TEXT NOT NULL UNIQUE,
         branch TEXT NOT NULL,
         base TEXT NOT NULL,
         agent TEXT NOT NULL,
         conversation TEXT NOT NULL,
         task TEXT NOT NULL,
         kept INTEGER NOT NULL DEFAULT 0,
         created_at INTEGER NOT NULL,
         PRIMARY KEY (account, multirun, lane)
     ) WITHOUT ROWID;",
    "DROP TABLE IF EXISTS space_connections;",
    "DROP INDEX IF EXISTS memory_events_changed;
     DROP INDEX IF EXISTS memory_facts_changed;
     ALTER TABLE memory_events DROP COLUMN sent;
     ALTER TABLE memory_events DROP COLUMN changed;
     ALTER TABLE memory_facts DROP COLUMN sent;
     ALTER TABLE memory_facts DROP COLUMN changed;
     ALTER TABLE memory_summaries DROP COLUMN sent;
     ALTER TABLE memory_summaries DROP COLUMN changed;
     ALTER TABLE memory_chunks DROP COLUMN backfill;
     DROP TABLE IF EXISTS memory_deleted;
     DROP TABLE IF EXISTS history_dirty;",
    "CREATE TABLE agent_run_ledger (
         run_id TEXT PRIMARY KEY,
         account TEXT NOT NULL,
         conversation_id TEXT NOT NULL,
         engine TEXT NOT NULL,
         mode TEXT NOT NULL,
         started_at INTEGER NOT NULL,
         updated_at INTEGER NOT NULL,
         state TEXT NOT NULL,
         tools INTEGER NOT NULL DEFAULT 0,
         files TEXT NOT NULL DEFAULT '[]'
     ) WITHOUT ROWID;
     CREATE INDEX agent_run_ledger_chat ON agent_run_ledger(account, conversation_id, started_at);",
    "CREATE TABLE agent_run_steps (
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
     ) WITHOUT ROWID;",
    "DROP TABLE memory_vectors;
     DROP TABLE memory_chunks;
     CREATE TABLE memory_sessions (
         account TEXT NOT NULL,
         id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         agent_id TEXT NOT NULL DEFAULT '',
         kind TEXT NOT NULL DEFAULT 'chat',
         title TEXT NOT NULL DEFAULT '',
         directory TEXT NOT NULL DEFAULT '',
         started_at INTEGER NOT NULL,
         ended_at INTEGER,
         summary TEXT,
         outline TEXT,
         PRIMARY KEY (account, id)
     ) WITHOUT ROWID;
     CREATE INDEX memory_sessions_space ON memory_sessions(account, space_id, started_at);
     CREATE TABLE memory_session_finalizations (
         account TEXT NOT NULL,
         session_id TEXT NOT NULL,
         summary_id INTEGER NOT NULL,
         summary_sync_id TEXT NOT NULL,
         PRIMARY KEY (account, session_id)
     ) WITHOUT ROWID;
     CREATE TABLE memory_observations (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         sync_id TEXT NOT NULL UNIQUE,
         account TEXT NOT NULL,
         session_id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         agent_id TEXT NOT NULL DEFAULT '',
         wing TEXT NOT NULL,
         room TEXT NOT NULL,
         type TEXT NOT NULL,
         title TEXT NOT NULL,
         content TEXT NOT NULL,
         tool_name TEXT,
         scope TEXT NOT NULL DEFAULT 'project',
         topic_key TEXT,
         normalized_hash TEXT NOT NULL,
         revision_count INTEGER NOT NULL DEFAULT 1,
         duplicate_count INTEGER NOT NULL DEFAULT 1,
         last_seen_at INTEGER,
         last_used_at INTEGER,
         pinned INTEGER NOT NULL DEFAULT 0,
         origin TEXT NOT NULL DEFAULT 'agent',
         trust TEXT NOT NULL DEFAULT 'trusted',
         reason TEXT NOT NULL DEFAULT '',
         source_conversation_id TEXT NOT NULL DEFAULT '',
         source_run_id TEXT NOT NULL DEFAULT '',
         review_after INTEGER,
         expires_at INTEGER,
         superseded_by_sync_id TEXT,
         created_at INTEGER NOT NULL,
         updated_at INTEGER NOT NULL,
         deleted_at INTEGER
     );
     CREATE INDEX memory_observations_scope ON memory_observations(account, space_id, agent_id, updated_at);
     CREATE INDEX memory_observations_topic ON memory_observations(account, topic_key) WHERE topic_key IS NOT NULL;
     CREATE INDEX memory_observations_hash ON memory_observations(account, normalized_hash);
     CREATE INDEX memory_observations_session ON memory_observations(account, session_id, created_at);
     CREATE INDEX memory_observations_review ON memory_observations(account, review_after)
         WHERE review_after IS NOT NULL AND deleted_at IS NULL;
     CREATE VIRTUAL TABLE memory_observations_fts USING fts5(
         title, content, tool_name, type, wing, topic_key,
         tokenize = 'trigram remove_diacritics 1',
         content = 'memory_observations', content_rowid = 'id'
     );
     CREATE TRIGGER memory_observations_ai AFTER INSERT ON memory_observations BEGIN
         INSERT INTO memory_observations_fts (rowid, title, content, tool_name, type, wing, topic_key)
         VALUES (new.id, new.title, new.content, new.tool_name, new.type, new.wing, new.topic_key);
     END;
     CREATE TRIGGER memory_observations_ad AFTER DELETE ON memory_observations BEGIN
         INSERT INTO memory_observations_fts (memory_observations_fts, rowid, title, content, tool_name, type, wing, topic_key)
         VALUES ('delete', old.id, old.title, old.content, old.tool_name, old.type, old.wing, old.topic_key);
     END;
     CREATE TRIGGER memory_observations_au AFTER UPDATE OF title, content, tool_name, type, wing, topic_key
         ON memory_observations BEGIN
         INSERT INTO memory_observations_fts (memory_observations_fts, rowid, title, content, tool_name, type, wing, topic_key)
         VALUES ('delete', old.id, old.title, old.content, old.tool_name, old.type, old.wing, old.topic_key);
         INSERT INTO memory_observations_fts (rowid, title, content, tool_name, type, wing, topic_key)
         VALUES (new.id, new.title, new.content, new.tool_name, new.type, new.wing, new.topic_key);
     END;
     CREATE TABLE memory_observation_versions (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         observation_id INTEGER NOT NULL REFERENCES memory_observations(id) ON DELETE CASCADE,
         title TEXT,
         content TEXT NOT NULL,
         version INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         UNIQUE (observation_id, version)
     );
     CREATE TABLE memory_relations (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         sync_id TEXT NOT NULL UNIQUE,
         account TEXT NOT NULL,
         source_id TEXT,
         target_id TEXT,
         relation TEXT NOT NULL DEFAULT 'pending',
         reason TEXT,
         evidence TEXT,
         confidence REAL,
         judgment_status TEXT NOT NULL DEFAULT 'pending',
         marked_by_actor TEXT,
         marked_by_kind TEXT,
         marked_by_model TEXT,
         session_id TEXT,
         superseded_at INTEGER,
         superseded_by_relation_id INTEGER REFERENCES memory_relations(id) ON DELETE SET NULL,
         created_at INTEGER NOT NULL,
         updated_at INTEGER NOT NULL
     );
     CREATE INDEX memory_relations_source ON memory_relations(account, source_id, judgment_status);
     CREATE INDEX memory_relations_target ON memory_relations(account, target_id, judgment_status);
     CREATE TABLE memory_prompts (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         sync_id TEXT NOT NULL UNIQUE,
         account TEXT NOT NULL,
         session_id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         agent_id TEXT NOT NULL DEFAULT '',
         content TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE INDEX memory_prompts_space ON memory_prompts(account, space_id, created_at);
     CREATE VIRTUAL TABLE memory_prompts_fts USING fts5(
         content, tokenize = 'trigram remove_diacritics 1',
         content = 'memory_prompts', content_rowid = 'id'
     );
     CREATE TRIGGER memory_prompts_ai AFTER INSERT ON memory_prompts BEGIN
         INSERT INTO memory_prompts_fts (rowid, content) VALUES (new.id, new.content);
     END;
     CREATE TRIGGER memory_prompts_ad AFTER DELETE ON memory_prompts BEGIN
         INSERT INTO memory_prompts_fts (memory_prompts_fts, rowid, content) VALUES ('delete', old.id, old.content);
     END;
     CREATE TABLE memory_drawers (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         drawer_id TEXT NOT NULL UNIQUE,
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         wing TEXT NOT NULL,
         room TEXT NOT NULL,
         hall TEXT NOT NULL DEFAULT 'general',
         source_kind TEXT NOT NULL,
         source_file TEXT NOT NULL,
         chunk_index INTEGER NOT NULL DEFAULT 0,
         title TEXT NOT NULL DEFAULT '',
         content TEXT NOT NULL,
         entities TEXT NOT NULL DEFAULT '',
         added_by TEXT NOT NULL DEFAULT '',
         url TEXT NOT NULL DEFAULT '',
         site TEXT NOT NULL DEFAULT '',
         app TEXT NOT NULL DEFAULT '',
         window_title TEXT NOT NULL DEFAULT '',
         capture_session TEXT NOT NULL DEFAULT '',
         ref_id TEXT NOT NULL DEFAULT '',
         content_hash TEXT NOT NULL DEFAULT '',
         filed_at INTEGER NOT NULL,
         authored_at INTEGER
     );
     CREATE INDEX memory_drawers_place ON memory_drawers(account, space_id, wing, room, filed_at);
     CREATE INDEX memory_drawers_source ON memory_drawers(account, source_file, chunk_index);
     CREATE VIRTUAL TABLE memory_drawers_fts USING fts5(
         title, content, entities, room,
         tokenize = 'trigram remove_diacritics 1',
         content = 'memory_drawers', content_rowid = 'id'
     );
     CREATE TRIGGER memory_drawers_ai AFTER INSERT ON memory_drawers BEGIN
         INSERT INTO memory_drawers_fts (rowid, title, content, entities, room)
         VALUES (new.id, new.title, new.content, new.entities, new.room);
     END;
     CREATE TRIGGER memory_drawers_ad AFTER DELETE ON memory_drawers BEGIN
         INSERT INTO memory_drawers_fts (memory_drawers_fts, rowid, title, content, entities, room)
         VALUES ('delete', old.id, old.title, old.content, old.entities, old.room);
     END;
     CREATE TABLE memory_closets (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         closet_id TEXT NOT NULL UNIQUE,
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         wing TEXT NOT NULL,
         room TEXT NOT NULL,
         source_file TEXT NOT NULL,
         text TEXT NOT NULL
     );
     CREATE INDEX memory_closets_source ON memory_closets(account, space_id, source_file);
     CREATE VIRTUAL TABLE memory_closets_fts USING fts5(
         text, tokenize = 'unicode61 remove_diacritics 2',
         content = 'memory_closets', content_rowid = 'id'
     );
     CREATE TRIGGER memory_closets_ai AFTER INSERT ON memory_closets BEGIN
         INSERT INTO memory_closets_fts (rowid, text) VALUES (new.id, new.text);
     END;
     CREATE TRIGGER memory_closets_ad AFTER DELETE ON memory_closets BEGIN
         INSERT INTO memory_closets_fts (memory_closets_fts, rowid, text) VALUES ('delete', old.id, old.text);
     END;
     CREATE TABLE memory_hallways (
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         wing TEXT NOT NULL,
         entity_a TEXT NOT NULL,
         entity_b TEXT NOT NULL,
         name_a TEXT NOT NULL,
         name_b TEXT NOT NULL,
         count INTEGER NOT NULL DEFAULT 1,
         rooms TEXT NOT NULL DEFAULT '[]',
         strength REAL NOT NULL DEFAULT 1.0,
         stability REAL NOT NULL DEFAULT 1.0,
         last_activated INTEGER NOT NULL,
         access_count INTEGER NOT NULL DEFAULT 0,
         created_at INTEGER NOT NULL,
         PRIMARY KEY (account, space_id, wing, entity_a, entity_b)
     ) WITHOUT ROWID;
     CREATE INDEX memory_hallways_b ON memory_hallways(account, space_id, entity_b);
     CREATE TABLE memory_vectors (
         kind TEXT NOT NULL,
         record_id INTEGER NOT NULL,
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         wing TEXT NOT NULL,
         everywhere INTEGER NOT NULL DEFAULT 0,
         model TEXT NOT NULL,
         dimensions INTEGER NOT NULL,
         text_hash TEXT NOT NULL,
         embedding BLOB NOT NULL,
         PRIMARY KEY (kind, record_id)
     ) WITHOUT ROWID;
     CREATE INDEX memory_vectors_scope ON memory_vectors(account, model, dimensions, space_id);
     CREATE TABLE memory_embed_leases (
         kind TEXT NOT NULL,
         record_id INTEGER NOT NULL,
         attempts INTEGER NOT NULL DEFAULT 0,
         lease_until INTEGER,
         due_at INTEGER NOT NULL DEFAULT 0,
         PRIMARY KEY (kind, record_id)
     ) WITHOUT ROWID;
     INSERT INTO memory_sessions (account, id, space_id, agent_id, kind, title, started_at)
         SELECT account, 'manual-' || space_id || '-' || CASE WHEN agent_id = '' THEN 'misty' ELSE agent_id END,
             space_id, agent_id, 'manual', 'Saved memories', min(created_at)
         FROM memory_facts GROUP BY account, space_id, agent_id;
     INSERT INTO memory_observations (sync_id, account, session_id, space_id, agent_id, wing, room, type,
             title, content, scope, normalized_hash, last_seen_at, last_used_at, origin, reason,
             source_conversation_id, source_run_id, review_after, created_at, updated_at)
         SELECT 'obs-' || lower(hex(randomblob(8))), account,
             'manual-' || space_id || '-' || CASE WHEN agent_id = '' THEN 'misty' ELSE agent_id END,
             space_id, agent_id, CASE WHEN agent_id = '' THEN 'space' ELSE 'agent:' || agent_id END,
             kind, kind, CASE WHEN length(content) > 80 THEN substr(content, 1, 79) || '…' ELSE content END,
             content, CASE WHEN space_id = '' THEN 'personal' ELSE 'project' END, memory_key, updated_at,
             last_used_at, 'migrated', reason, source_conversation_id, source_invocation_id,
             CASE WHEN kind = 'preference' THEN updated_at + 7776000000 END, created_at, updated_at
         FROM memory_facts ORDER BY created_at;
     INSERT OR IGNORE INTO memory_drawers (drawer_id, account, space_id, wing, room, hall, source_kind,
             source_file, chunk_index, title, content, url, site, app, window_title, capture_session,
             ref_id, content_hash, filed_at, authored_at, added_by)
         SELECT 'drawer_space_' || CASE e.kind WHEN 'voice' THEN 'dictation' WHEN 'recording' THEN 'recordings'
                 WHEN 'note' THEN 'notes' WHEN 'screen' THEN 'captures' ELSE 'pages' END
                 || '_' || lower(hex(randomblob(8))),
             e.account, e.space_id, 'space',
             CASE e.kind WHEN 'voice' THEN 'dictation' WHEN 'recording' THEN 'recordings'
                 WHEN 'note' THEN 'notes' WHEN 'screen' THEN 'captures' ELSE 'pages' END,
             'general', e.kind, 'moment:' || e.id, 0, e.title,
             CASE WHEN trim(e.body) = '' THEN e.title ELSE e.body END,
             e.url, e.site, e.app, e.window_title, e.session_id, e.ref_id, '', e.updated_at, e.occurred_at,
             'person'
         FROM memory_events e
         WHERE e.same_as IS NULL AND trim(e.title || e.body) <> '';
     INSERT OR IGNORE INTO memory_sessions (account, id, space_id, kind, title, started_at, ended_at, summary, outline)
         SELECT account,
             CASE WHEN surface_id LIKE 'recap-%' THEN 'recap:' || space_id || ':' || substr(surface_id, 7)
                  WHEN surface_id LIKE 'manual-%' THEN 'summary-' || substr(surface_id, 8)
                  ELSE 'summary-' || surface_id END,
             space_id,
             CASE WHEN surface_id LIKE 'recap-%' THEN 'recap' ELSE 'manual' END,
             title, updated_at, updated_at, text, outline
         FROM memory_summaries;
     DROP TABLE memory_events;
     DROP TABLE memory_facts;
     DROP TABLE memory_summaries;",
    "UPDATE agent_chats SET kind = 'studio' WHERE kind = 'office';",
    "DROP TABLE IF EXISTS memory_observations_fts;
     DROP TABLE IF EXISTS memory_prompts_fts;
     DROP TABLE IF EXISTS memory_drawers_fts;
     DROP TABLE IF EXISTS memory_closets_fts;
     DROP TABLE IF EXISTS memory_observation_versions;
     DROP TABLE IF EXISTS memory_relations;
     DROP TABLE IF EXISTS memory_observations;
     DROP TABLE IF EXISTS memory_session_finalizations;
     DROP TABLE IF EXISTS memory_sessions;
     DROP TABLE IF EXISTS memory_prompts;
     DROP TABLE IF EXISTS memory_drawers;
     DROP TABLE IF EXISTS memory_closets;
     DROP TABLE IF EXISTS memory_hallways;
     DROP TABLE IF EXISTS memory_embed_leases;
     DELETE FROM agent_chats
         WHERE kind IN ('workflow_method', 'workflow_schedule', 'workflow_replay', 'workflow_vector');",
    "DROP TABLE IF EXISTS extension_journal;
     DROP TABLE IF EXISTS extension_removals;
     DROP TABLE IF EXISTS extension_approvals;
     DROP TABLE IF EXISTS memory_vectors;
     DROP TABLE IF EXISTS site_permissions;
     DROP TABLE IF EXISTS downloads;
     DROP TABLE IF EXISTS visits;",
    "CREATE TABLE agent_folders (
         account TEXT NOT NULL,
         agent_id TEXT NOT NULL,
         path TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, agent_id)
     ) WITHOUT ROWID;",
    "CREATE TABLE chat_folders (
         account TEXT NOT NULL,
         conversation_id TEXT NOT NULL,
         path TEXT NOT NULL,
         kind TEXT NOT NULL CHECK (kind IN ('project', 'scratch')),
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, conversation_id)
     ) WITHOUT ROWID;
     CREATE TABLE project_folders (
         account TEXT NOT NULL,
         path TEXT NOT NULL,
         added_at INTEGER NOT NULL,
         last_used_at INTEGER NOT NULL,
         PRIMARY KEY (account, path)
     ) WITHOUT ROWID;
     DROP TABLE IF EXISTS space_folders;",
    "CREATE TABLE projects_home (
         account TEXT NOT NULL PRIMARY KEY,
         path TEXT NOT NULL,
         updated_at INTEGER NOT NULL
     ) WITHOUT ROWID;",
    "DELETE FROM agent_chats
         WHERE kind IN ('conversation', 'collaboration')
           AND EXISTS (SELECT 1 FROM chat_folders f
                       WHERE f.kind = 'project' AND f.account = agent_chats.account
                         AND f.conversation_id = agent_chats.id);
     DELETE FROM agent_chats
         WHERE kind = 'notebook'
           AND EXISTS (SELECT 1 FROM chat_folders f
                       WHERE f.kind = 'project' AND f.account = agent_chats.account
                         AND 'conversation:' || f.conversation_id = agent_chats.id);
     DELETE FROM engine_sessions
         WHERE EXISTS (SELECT 1 FROM chat_folders f
                       WHERE f.kind = 'project' AND f.account = engine_sessions.account
                         AND f.conversation_id = engine_sessions.conversation_id);
     DELETE FROM chat_folders WHERE kind = 'project';",
    "CREATE TABLE agent_browser_log (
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
     CREATE INDEX agent_browser_log_account ON agent_browser_log(account, at);",
    "CREATE TEMP TABLE scratch_chats AS
         SELECT c.account AS account, c.id AS id FROM agent_chats c
         WHERE c.kind = 'conversation'
           AND COALESCE(json_extract(c.document, '$.place'), '') <> 'studio'
           AND NOT EXISTS (SELECT 1 FROM agent_chats l
                           WHERE l.account = c.account AND l.kind = 'lesson' AND l.id = c.id)
           AND NOT EXISTS (SELECT 1 FROM agent_chats t
                           WHERE t.account = c.account
                             AND t.kind IN ('tutor_notebook', 'tutor_job')
                             AND instr(t.document, c.id) > 0)
           AND NOT EXISTS (SELECT 1 FROM chat_folders f
                           WHERE f.account = c.account AND f.conversation_id = c.id
                             AND f.kind = 'project');
     DELETE FROM engine_sessions
         WHERE EXISTS (SELECT 1 FROM scratch_chats s
                       WHERE s.account = engine_sessions.account
                         AND s.id = engine_sessions.conversation_id);
     DELETE FROM chat_folders
         WHERE EXISTS (SELECT 1 FROM scratch_chats s
                       WHERE s.account = chat_folders.account
                         AND s.id = chat_folders.conversation_id);
     DELETE FROM agent_chats
         WHERE kind IN ('collaboration', 'composer')
           AND EXISTS (SELECT 1 FROM scratch_chats s
                       WHERE s.account = agent_chats.account AND s.id = agent_chats.id);
     DELETE FROM agent_chats
         WHERE kind = 'notebook'
           AND EXISTS (SELECT 1 FROM scratch_chats s
                       WHERE s.account = agent_chats.account
                         AND 'conversation:' || s.id = agent_chats.id);
     DELETE FROM agent_chats
         WHERE kind = 'conversation'
           AND EXISTS (SELECT 1 FROM scratch_chats s
                       WHERE s.account = agent_chats.account AND s.id = agent_chats.id);
     DROP TABLE scratch_chats;",
    "CREATE VIRTUAL TABLE chat_recall USING fts5(
         text, account UNINDEXED, agent_id UNINDEXED, conversation UNINDEXED,
         role UNINDEXED, at UNINDEXED, tokenize = 'trigram'
     );
     CREATE TABLE chat_recall_seen (
         account TEXT NOT NULL,
         conversation TEXT NOT NULL,
         message TEXT NOT NULL,
         PRIMARY KEY (account, conversation, message)
     ) WITHOUT ROWID;
     INSERT INTO chat_recall (text, account, agent_id, conversation, role, at)
         SELECT json_extract(m.value, '$.content'), c.account,
                COALESCE(json_extract(c.document, '$.agentId'), ''), c.id,
                COALESCE(json_extract(m.value, '$.role'), ''),
                COALESCE(json_extract(m.value, '$.createdAt'), '')
         FROM agent_chats c, json_each(c.document, '$.messages') m
         WHERE c.kind = 'conversation'
           AND COALESCE(json_extract(m.value, '$.state'), 'completed') = 'completed'
           AND trim(COALESCE(json_extract(m.value, '$.content'), '')) <> '';
     INSERT OR IGNORE INTO chat_recall_seen (account, conversation, message)
         SELECT c.account, c.id, json_extract(m.value, '$.id')
         FROM agent_chats c, json_each(c.document, '$.messages') m
         WHERE c.kind = 'conversation'
           AND COALESCE(json_extract(m.value, '$.state'), 'completed') = 'completed'
           AND trim(COALESCE(json_extract(m.value, '$.content'), '')) <> ''
           AND json_extract(m.value, '$.id') IS NOT NULL;",
    "CREATE TABLE agent_chat_messages (
         account TEXT NOT NULL,
         conversation TEXT NOT NULL,
         seq INTEGER NOT NULL,
         id TEXT NOT NULL,
         document TEXT NOT NULL,
         PRIMARY KEY (account, conversation, seq),
         UNIQUE (account, conversation, id)
     ) WITHOUT ROWID;
     CREATE INDEX agent_chat_messages_window
         ON agent_chat_messages (account, conversation, seq DESC);
     INSERT OR IGNORE INTO agent_chat_messages (account, conversation, seq, id, document)
         SELECT c.account, c.id, CAST(m.key AS INTEGER), json_extract(m.value, '$.id'), m.value
         FROM agent_chats c, json_each(c.document, '$.messages') m
         WHERE c.kind = 'conversation' AND json_extract(m.value, '$.id') IS NOT NULL;
     UPDATE agent_chats SET document = json_remove(document, '$.messages')
         WHERE kind = 'conversation';
     DROP TABLE chat_recall;
     DROP TABLE chat_recall_seen;
     CREATE VIRTUAL TABLE chat_recall USING fts5(
         text, account UNINDEXED, agent_id UNINDEXED, conversation UNINDEXED,
         role UNINDEXED, at UNINDEXED, message UNINDEXED, tokenize = 'trigram'
     );
     CREATE TABLE chat_recall_seen (
         account TEXT NOT NULL,
         conversation TEXT NOT NULL,
         message TEXT NOT NULL,
         recall_rowid INTEGER NOT NULL,
         PRIMARY KEY (account, conversation, message)
     ) WITHOUT ROWID;
     CREATE TEMP TABLE chat_recall_seed AS
         SELECT ROW_NUMBER() OVER (ORDER BY c.account, c.id, m.seq) AS recall_rowid,
                m.document AS document, c.account AS account, c.id AS conversation,
                COALESCE(json_extract(c.document, '$.agentId'), '') AS agent_id
         FROM agent_chat_messages m JOIN agent_chats c
           ON c.account = m.account AND c.id = m.conversation AND c.kind = 'conversation'
         WHERE COALESCE(json_extract(m.document, '$.state'), 'completed') = 'completed'
           AND trim(COALESCE(json_extract(m.document, '$.content'), '')) <> '';
     INSERT INTO chat_recall (rowid, text, account, agent_id, conversation, role, at, message)
         SELECT recall_rowid, json_extract(document, '$.content'), account, agent_id, conversation,
                COALESCE(json_extract(document, '$.role'), ''),
                COALESCE(json_extract(document, '$.createdAt'), ''),
                COALESCE(json_extract(document, '$.id'), '')
         FROM chat_recall_seed;
     INSERT INTO chat_recall_seen (account, conversation, message, recall_rowid)
         SELECT account, conversation, json_extract(document, '$.id'), recall_rowid
         FROM chat_recall_seed;
     DROP TABLE chat_recall_seed;",
    "CREATE TABLE files_agent_trash (
         id INTEGER PRIMARY KEY,
         original_path TEXT NOT NULL,
         holding_path TEXT,
         agent_id TEXT NOT NULL,
         chat_id TEXT,
         trashed_at INTEGER NOT NULL,
         space_id TEXT,
         drive_item_id TEXT
     );
     CREATE INDEX files_agent_trash_drive ON files_agent_trash (space_id, drive_item_id);",
    "CREATE TABLE files_starred (
         path TEXT PRIMARY KEY,
         starred_at INTEGER NOT NULL
     ) WITHOUT ROWID;
     CREATE TABLE files_recent (
         path TEXT PRIMARY KEY,
         opened_at INTEGER NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX files_recent_opened ON files_recent (opened_at DESC);
     CREATE TABLE files_trash_ledger (
         id TEXT PRIMARY KEY,
         original_path TEXT NOT NULL,
         trashed_path TEXT NOT NULL,
         trashed_at INTEGER NOT NULL,
         kind TEXT NOT NULL,
         size INTEGER NOT NULL
     ) WITHOUT ROWID;",
    "CREATE TABLE thread_work (
         account TEXT NOT NULL,
         conversation_id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         agent_id TEXT NOT NULL DEFAULT '',
         folder TEXT NOT NULL,
         state TEXT NOT NULL DEFAULT 'idle'
             CHECK (state IN ('idle', 'working', 'landing', 'held', 'clashed')),
         started INTEGER NOT NULL DEFAULT 0,
         clashes TEXT NOT NULL DEFAULT '[]',
         note TEXT NOT NULL DEFAULT '',
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, conversation_id)
     ) WITHOUT ROWID;
     CREATE UNIQUE INDEX thread_work_folder ON thread_work (space_id, folder);
     CREATE TABLE thread_outputs (
         account TEXT NOT NULL,
         conversation_id TEXT NOT NULL,
         path TEXT NOT NULL,
         landed_at INTEGER NOT NULL,
         PRIMARY KEY (account, conversation_id, path)
     ) WITHOUT ROWID;",
    "CREATE VIRTUAL TABLE agent_memory_recall USING fts5(
         text, title UNINDEXED, space_id UNINDEXED, agent_id UNINDEXED,
         file UNINDEXED, stamp UNINDEXED, tokenize = 'trigram'
     );",
    "CREATE TABLE registry_shards (
         sha256 TEXT PRIMARY KEY,
         body TEXT NOT NULL
     ) WITHOUT ROWID;",
    "CREATE TABLE registry_installs (
         kind TEXT NOT NULL,
         id TEXT NOT NULL,
         digest TEXT NOT NULL,
         placed TEXT NOT NULL,
         installed_at INTEGER NOT NULL,
         PRIMARY KEY (kind, id)
     ) WITHOUT ROWID;",
    "CREATE TABLE browser_history (
         url TEXT PRIMARY KEY,
         title TEXT NOT NULL DEFAULT '',
         visits INTEGER NOT NULL DEFAULT 0,
         typed INTEGER NOT NULL DEFAULT 0,
         last_visit INTEGER NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX browser_history_recent ON browser_history(last_visit);
     CREATE TABLE browser_downloads (
         id TEXT PRIMARY KEY,
         url TEXT NOT NULL,
         path TEXT NOT NULL,
         space_id TEXT NOT NULL DEFAULT '',
         state TEXT NOT NULL,
         error TEXT,
         started_at INTEGER NOT NULL,
         finished_at INTEGER
     ) WITHOUT ROWID;
     CREATE INDEX browser_downloads_started ON browser_downloads(started_at);",
    "CREATE TABLE installed_apps (
         app_id TEXT PRIMARY KEY,
         version TEXT NOT NULL,
         permissions TEXT NOT NULL DEFAULT '[]',
         installed_at INTEGER NOT NULL
     ) WITHOUT ROWID;",
    "ALTER TABLE agent_run_ledger ADD COLUMN agent_id TEXT NOT NULL DEFAULT '';",
    "CREATE TABLE agent_file_grants (
         id TEXT PRIMARY KEY,
         agent_id TEXT NOT NULL,
         root TEXT NOT NULL,
         caps TEXT NOT NULL,
         kind TEXT NOT NULL,
         label TEXT NOT NULL DEFAULT '',
         created_at INTEGER NOT NULL,
         expires_at INTEGER NOT NULL,
         revoked_at INTEGER
     ) WITHOUT ROWID;
     CREATE INDEX agent_file_grants_agent ON agent_file_grants (agent_id, expires_at);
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
     CREATE INDEX agent_file_audit_agent ON agent_file_audit (agent_id, at DESC);",
    "DROP TABLE IF EXISTS thread_work;
     DROP TABLE IF EXISTS thread_outputs;
     DELETE FROM agent_memory_recall;
     DELETE FROM settings_state WHERE scope IN ('drive:cache-limit', 'drive:large-file-limit');
     CREATE TABLE project_clones (
         account_id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         project_id TEXT NOT NULL,
         path TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account_id, space_id, project_id)
     ) WITHOUT ROWID;
     CREATE TABLE chat_projects (
         account TEXT NOT NULL,
         conversation_id TEXT NOT NULL,
         space_id TEXT NOT NULL,
         project_id TEXT NOT NULL,
         repo TEXT NOT NULL DEFAULT '',
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, conversation_id)
     ) WITHOUT ROWID;",
    "ALTER TABLE chat_projects ADD COLUMN project_key TEXT NOT NULL DEFAULT '';
     ALTER TABLE chat_projects ADD COLUMN project_name TEXT NOT NULL DEFAULT '';
     ALTER TABLE chat_projects ADD COLUMN task_key TEXT NOT NULL DEFAULT '';",
    "CREATE TEMP TABLE studio_chats AS
         SELECT account, id FROM agent_chats
         WHERE kind = 'conversation'
           AND COALESCE(json_extract(document, '$.place'), '') = 'studio';
     DELETE FROM agent_chat_messages
         WHERE EXISTS (SELECT 1 FROM studio_chats s
                       WHERE s.account = agent_chat_messages.account
                         AND s.id = agent_chat_messages.conversation);
     DELETE FROM chat_recall
         WHERE EXISTS (SELECT 1 FROM studio_chats s
                       WHERE s.account = chat_recall.account AND s.id = chat_recall.conversation);
     DELETE FROM chat_recall_seen
         WHERE EXISTS (SELECT 1 FROM studio_chats s
                       WHERE s.account = chat_recall_seen.account
                         AND s.id = chat_recall_seen.conversation);
     DELETE FROM engine_sessions
         WHERE EXISTS (SELECT 1 FROM studio_chats s
                       WHERE s.account = engine_sessions.account
                         AND s.id = engine_sessions.conversation_id);
     DELETE FROM agent_chats
         WHERE kind = 'studio'
            OR (kind = 'conversation'
                AND COALESCE(json_extract(document, '$.place'), '') = 'studio');
     DROP TABLE studio_chats;",
    "DELETE FROM agent_chats
         WHERE kind IN ('lesson', 'course', 'tutor_notebook', 'tutor_deck', 'tutor_guide',
                        'tutor_job', 'tutor_index');
     DELETE FROM settings_state
         WHERE scope IN ('search:text-model', 'search:picture-model', 'search:captions-model',
                         'speech:voice-model', 'permission:screen-capture',
                         'permission:dictation-typing');",
    "CREATE TABLE IF NOT EXISTS project_key_groups (
         account TEXT NOT NULL,
         project_id TEXT NOT NULL,
         state BLOB NOT NULL,
         keys BLOB NOT NULL,
         cursor INTEGER NOT NULL DEFAULT 0,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, project_id)
     ) WITHOUT ROWID;
     CREATE TABLE IF NOT EXISTS project_trust_pins (
         account TEXT PRIMARY KEY,
         pins BLOB NOT NULL
     ) WITHOUT ROWID;
     CREATE TABLE IF NOT EXISTS project_repo_clones (
         account TEXT NOT NULL,
         project_id TEXT NOT NULL,
         path TEXT NOT NULL,
         cursor TEXT NOT NULL DEFAULT '{}',
         PRIMARY KEY (account, project_id)
     ) WITHOUT ROWID;",
    "CREATE TABLE IF NOT EXISTS project_chat_branches (
         account TEXT NOT NULL,
         conversation TEXT NOT NULL,
         project_id TEXT NOT NULL,
         branch TEXT NOT NULL,
         mode TEXT NOT NULL CHECK (mode IN ('direct', 'worktree')),
         folder TEXT NOT NULL,
         PRIMARY KEY (account, conversation)
     ) WITHOUT ROWID;",
    "CREATE TEMP TABLE old_chats AS
         SELECT account, id FROM agent_chats c
         WHERE kind = 'conversation'
           AND NOT EXISTS (SELECT 1 FROM project_chat_branches b
                           WHERE b.account = c.account AND b.conversation = c.id);
     DELETE FROM agent_chat_messages
         WHERE EXISTS (SELECT 1 FROM old_chats o
                       WHERE o.account = agent_chat_messages.account
                         AND o.id = agent_chat_messages.conversation);
     DELETE FROM chat_recall
         WHERE EXISTS (SELECT 1 FROM old_chats o
                       WHERE o.account = chat_recall.account AND o.id = chat_recall.conversation);
     DELETE FROM chat_recall_seen
         WHERE EXISTS (SELECT 1 FROM old_chats o
                       WHERE o.account = chat_recall_seen.account
                         AND o.id = chat_recall_seen.conversation);
     DELETE FROM engine_sessions
         WHERE EXISTS (SELECT 1 FROM old_chats o
                       WHERE o.account = engine_sessions.account
                         AND o.id = engine_sessions.conversation_id);
     DELETE FROM agent_chats
         WHERE kind = 'collaboration'
           AND EXISTS (SELECT 1 FROM old_chats o
                       WHERE o.account = agent_chats.account AND o.id = agent_chats.id);
     DELETE FROM agent_chats
         WHERE kind = 'notebook'
           AND EXISTS (SELECT 1 FROM old_chats o
                       WHERE o.account = agent_chats.account
                         AND 'conversation:' || o.id = agent_chats.id);
     DELETE FROM agent_chats
         WHERE kind = 'conversation'
           AND EXISTS (SELECT 1 FROM old_chats o
                       WHERE o.account = agent_chats.account AND o.id = agent_chats.id);
     DROP TABLE old_chats;
     DROP TABLE IF EXISTS chat_folders;
     DROP TABLE IF EXISTS agent_folders;
     DROP TABLE IF EXISTS project_clones;
     DROP TABLE IF EXISTS chat_projects;
     DROP TABLE IF EXISTS thread_work;
     DROP TABLE IF EXISTS thread_outputs;
     DROP TABLE IF EXISTS space_folders;
     DROP TABLE IF EXISTS multirun_worktrees;",
    "ALTER TABLE project_chat_branches ADD COLUMN live_cursor INTEGER NOT NULL DEFAULT 0;
     CREATE TABLE IF NOT EXISTS project_joined_branches (
         account TEXT NOT NULL,
         project_id TEXT NOT NULL,
         branch TEXT NOT NULL,
         folder TEXT NOT NULL,
         PRIMARY KEY (account, project_id, branch)
     ) WITHOUT ROWID;",
    "DROP TABLE IF EXISTS projects_home;",
    "DELETE FROM agent_memory_recall WHERE space_id = '';",
    "CREATE TABLE IF NOT EXISTS chat_outputs (
         account TEXT NOT NULL,
         conversation TEXT NOT NULL,
         path TEXT NOT NULL,
         space_id TEXT NOT NULL,
         artifact_id TEXT NOT NULL,
         version INTEGER NOT NULL,
         PRIMARY KEY (account, conversation, path)
     ) WITHOUT ROWID;",
    "DROP TABLE IF EXISTS project_joined_branches;
     DROP TABLE IF EXISTS project_chat_branches;
     DROP TABLE IF EXISTS project_repo_clones;",
    "CREATE TABLE IF NOT EXISTS chat_side_chats (
         thread TEXT PRIMARY KEY,
         parent TEXT NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX IF NOT EXISTS chat_side_chats_parent ON chat_side_chats (parent);",
    "DROP TABLE IF EXISTS site_permissions;
     DROP TABLE IF EXISTS browser_history;
     DROP TABLE IF EXISTS browser_downloads;
     DROP TABLE IF EXISTS downloads;
     DROP TABLE IF EXISTS visits;
     DROP TABLE IF EXISTS history_dirty;",
    "DROP TABLE IF EXISTS files_starred;
     DROP TABLE IF EXISTS files_recent;
     DROP TABLE IF EXISTS kura_approvals;",
    "UPDATE agent_file_grants SET revoked_at = expires_at
         WHERE revoked_at IS NULL AND expires_at <= CAST(strftime('%s', 'now') AS INTEGER) * 1000;
     DROP INDEX agent_file_grants_agent;
     ALTER TABLE agent_file_grants DROP COLUMN kind;
     ALTER TABLE agent_file_grants DROP COLUMN expires_at;
     CREATE INDEX agent_file_grants_agent ON agent_file_grants (agent_id, revoked_at);",
    "DROP TABLE IF EXISTS registry_shards;
     DROP TABLE IF EXISTS registry_installs;",
    "DROP TABLE IF EXISTS project_key_groups;
     DROP TABLE IF EXISTS project_trust_pins;
     DELETE FROM agent_memory_recall WHERE instr(space_id, '/') = 0;",
    "CREATE TABLE IF NOT EXISTS repository_clones (
         account TEXT NOT NULL,
         remote_key TEXT NOT NULL,
         path TEXT NOT NULL,
         added_at INTEGER NOT NULL,
         PRIMARY KEY (account, remote_key)
     ) WITHOUT ROWID;
     CREATE TABLE IF NOT EXISTS repository_worktrees (
         account TEXT NOT NULL,
         thread TEXT NOT NULL,
         remote_key TEXT NOT NULL,
         clone TEXT NOT NULL,
         admin TEXT NOT NULL,
         folder TEXT NOT NULL,
         base TEXT NOT NULL,
         added_at INTEGER NOT NULL,
         PRIMARY KEY (account, thread)
     ) WITHOUT ROWID;",
    "ALTER TABLE agent_run_ledger ADD COLUMN usage_profile TEXT;
     ALTER TABLE agent_run_ledger ADD COLUMN usage_space TEXT;
     ALTER TABLE agent_run_ledger ADD COLUMN usage_model TEXT;
     ALTER TABLE agent_run_ledger ADD COLUMN usage_snapshot TEXT;
     CREATE INDEX agent_run_usage ON agent_run_ledger(account, usage_profile, usage_space, started_at DESC)
         WHERE usage_snapshot IS NOT NULL;",
    "CREATE TABLE web_history (
         store TEXT NOT NULL,
         url TEXT NOT NULL,
         title TEXT NOT NULL DEFAULT '',
         visits INTEGER NOT NULL DEFAULT 0,
         typed INTEGER NOT NULL DEFAULT 0,
         last_visit INTEGER NOT NULL,
         PRIMARY KEY (store, url)
     ) WITHOUT ROWID;
     CREATE INDEX web_history_recent ON web_history (store, last_visit);",
    "CREATE TABLE agent_signins (
         store TEXT NOT NULL,
         site TEXT NOT NULL,
         PRIMARY KEY (store, site)
     ) WITHOUT ROWID;",
    "CREATE TABLE IF NOT EXISTS event_store (
         seq INTEGER PRIMARY KEY AUTOINCREMENT,
         account TEXT NOT NULL,
         aggregate_kind TEXT NOT NULL,
         aggregate_id TEXT NOT NULL,
         event_kind TEXT NOT NULL,
         payload_json TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE INDEX IF NOT EXISTS event_store_account_seq ON event_store (account, seq);
     CREATE INDEX IF NOT EXISTS event_store_aggregate ON event_store (aggregate_kind, aggregate_id, seq);

     CREATE TABLE IF NOT EXISTS command_receipts (
         command_id TEXT PRIMARY KEY,
         account TEXT NOT NULL,
         result_seq INTEGER NOT NULL,
         status TEXT NOT NULL,
         response_json TEXT NOT NULL,
         created_at INTEGER NOT NULL
     ) WITHOUT ROWID;

     CREATE TABLE IF NOT EXISTS outbox_effects (
         id INTEGER PRIMARY KEY AUTOINCREMENT,
         account TEXT NOT NULL,
         seq INTEGER NOT NULL,
         effect_kind TEXT NOT NULL,
         payload_json TEXT NOT NULL,
         status TEXT NOT NULL DEFAULT 'pending',
         attempts INTEGER NOT NULL DEFAULT 0,
         last_error TEXT,
         created_at INTEGER NOT NULL,
         updated_at INTEGER NOT NULL
     );
     CREATE INDEX IF NOT EXISTS outbox_effects_pending ON outbox_effects (account, status, id);

     CREATE TABLE IF NOT EXISTS environment_presets (
         preset_id TEXT PRIMARY KEY,
         account TEXT NOT NULL,
         name TEXT NOT NULL,
         spec_json TEXT NOT NULL,
         revision INTEGER NOT NULL DEFAULT 1,
         updated_at INTEGER NOT NULL
     ) WITHOUT ROWID;

     CREATE TABLE IF NOT EXISTS workspace_env_overrides (
         account TEXT NOT NULL,
         workspace_id TEXT NOT NULL,
         preset_id TEXT,
         override_json TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, workspace_id)
     ) WITHOUT ROWID;

     CREATE TABLE IF NOT EXISTS session_env_overrides (
         account TEXT NOT NULL,
         session_id TEXT NOT NULL,
         override_json TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, session_id)
     ) WITHOUT ROWID;

     CREATE TABLE IF NOT EXISTS device_checkout_bindings (
         account TEXT NOT NULL,
         device_id TEXT NOT NULL,
         workspace_id TEXT NOT NULL,
         checkout_id TEXT NOT NULL,
         is_git INTEGER NOT NULL DEFAULT 1,
         branch TEXT,
         worktree_name TEXT,
         local_path TEXT NOT NULL,
         head_sha TEXT,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, device_id, workspace_id, checkout_id)
     ) WITHOUT ROWID;

     CREATE TABLE IF NOT EXISTS agent_sessions (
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
     CREATE INDEX IF NOT EXISTS agent_sessions_account ON agent_sessions (account, archived, last_activity_at DESC);

     CREATE TABLE IF NOT EXISTS runtime_bindings (
         binding_id TEXT PRIMARY KEY,
         session_id TEXT NOT NULL,
         device_id TEXT NOT NULL,
         kind TEXT NOT NULL,
         native_session_id TEXT,
         pty_id TEXT,
         alive INTEGER NOT NULL DEFAULT 1,
         updated_at INTEGER NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX IF NOT EXISTS runtime_bindings_session ON runtime_bindings (session_id, alive);

     CREATE TABLE IF NOT EXISTS thread_turns (
         session_id TEXT NOT NULL,
         turn_seq INTEGER NOT NULL,
         user_prompt TEXT NOT NULL,
         assistant_reply TEXT NOT NULL DEFAULT '',
         tool_summaries_json TEXT NOT NULL DEFAULT '[]',
         touched_files_json TEXT NOT NULL DEFAULT '[]',
         diff_stat TEXT NOT NULL DEFAULT '',
         attachment_refs_json TEXT NOT NULL DEFAULT '[]',
         task_refs_json TEXT NOT NULL DEFAULT '[]',
         input_tokens INTEGER NOT NULL DEFAULT 0,
         output_tokens INTEGER NOT NULL DEFAULT 0,
         created_at INTEGER NOT NULL,
         PRIMARY KEY (session_id, turn_seq)
     ) WITHOUT ROWID;

     CREATE TABLE IF NOT EXISTS context_checkpoints (
         checkpoint_id TEXT PRIMARY KEY,
         session_id TEXT NOT NULL,
         version INTEGER NOT NULL,
         parent_checkpoint_id TEXT,
         from_turn_seq INTEGER NOT NULL,
         to_turn_seq INTEGER NOT NULL,
         sha256 TEXT NOT NULL,
         source TEXT NOT NULL,
         summary_markdown TEXT NOT NULL,
         structured_json TEXT NOT NULL,
         created_at INTEGER NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX IF NOT EXISTS context_checkpoints_session ON context_checkpoints (session_id, version DESC);

     CREATE TABLE IF NOT EXISTS remote_host_projections (
         account TEXT NOT NULL,
         host_device_id TEXT NOT NULL,
         last_seq INTEGER NOT NULL DEFAULT 0,
         snapshot_json TEXT NOT NULL,
         updated_at INTEGER NOT NULL,
         PRIMARY KEY (account, host_device_id)
     ) WITHOUT ROWID;

     CREATE TABLE IF NOT EXISTS task_execution_queue (
         execution_id TEXT PRIMARY KEY,
         account TEXT NOT NULL,
         space_id TEXT NOT NULL,
         task_id TEXT NOT NULL,
         session_id TEXT,
         workspace_id TEXT NOT NULL,
         checkout_id TEXT NOT NULL,
         target_device_id TEXT NOT NULL,
         mode TEXT NOT NULL,
         completion_policy TEXT NOT NULL DEFAULT 'human_review',
         state TEXT NOT NULL DEFAULT 'queued',
         idempotency_key TEXT NOT NULL UNIQUE,
         progress_summary TEXT NOT NULL DEFAULT '',
         last_error TEXT,
         created_at INTEGER NOT NULL,
         updated_at INTEGER NOT NULL
     ) WITHOUT ROWID;
     CREATE INDEX IF NOT EXISTS task_execution_queue_task ON task_execution_queue (space_id, task_id, updated_at DESC);

     CREATE VIRTUAL TABLE IF NOT EXISTS workspace_memory_recall USING fts5(
         text,
         title,
         workspace_id UNINDEXED,
         file UNINDEXED,
         stamp UNINDEXED,
         tokenize = 'trigram'
     );",
    "CREATE TABLE IF NOT EXISTS bots (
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
     CREATE INDEX IF NOT EXISTS bots_account_updated ON bots (account, archived, updated_at DESC);",
];

#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn in_home(home: &Path) -> Self {
        Self::at(crate::keychain::home_data_dir(home).join("misty.db"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn connect(&self) -> rusqlite::Result<Connection> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(format!("Could not create the data folder: {error}")),
                )
            })?;
        }
        let mut attempt = 0;
        let connection = loop {
            match self.open_once() {
                Ok(connection) => break connection,
                Err(error) if attempt < 40 && is_busy(&error) => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(error) => return Err(error),
            }
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600));
        }
        Ok(connection)
    }

    fn open_once(&self) -> rusqlite::Result<Connection> {
        let mut connection = fs::open_sqlite(&self.path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;",
        )?;
        migrate(&mut connection)?;
        Ok(connection)
    }
}

fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if matches!(failure.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

fn version(connection: &Connection) -> rusqlite::Result<i64> {
    connection.query_row("PRAGMA user_version", [], |row| row.get(0))
}

pub fn migrate(connection: &mut Connection) -> rusqlite::Result<()> {
    if version(connection)? as usize >= MIGRATIONS.len() {
        return refuse_newer(connection);
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = version(&transaction)? as usize;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        transaction.execute_batch(sql)?;
        transaction.execute_batch(&format!("PRAGMA user_version = {}", index + 1))?;
    }
    transaction.commit()
}

fn refuse_newer(connection: &Connection) -> rusqlite::Result<()> {
    if version(connection)? as usize > MIGRATIONS.len() {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_SCHEMA),
            Some("This data was written by a newer Misty. Update Misty to open it.".into()),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
