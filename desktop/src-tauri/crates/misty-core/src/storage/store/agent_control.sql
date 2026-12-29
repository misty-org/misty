-- 82: Local security and execution tables for Agent Control (device trust blocklist,
-- monotonic Bot card watermarks, local daily usage hard-stop, per-Bot site sign-ins,
-- and finished queue idempotency).

CREATE TABLE IF NOT EXISTS local_bot_card_watermarks (
    account TEXT NOT NULL,
    bot_id TEXT NOT NULL,
    max_card_version INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account, bot_id)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS local_removed_devices (
    account TEXT NOT NULL,
    device_id TEXT NOT NULL,
    revoked_at INTEGER NOT NULL,
    PRIMARY KEY (account, device_id)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS local_bot_daily_usage (
    account TEXT NOT NULL,
    bot_id TEXT NOT NULL,
    day_key TEXT NOT NULL,
    working_seconds INTEGER NOT NULL DEFAULT 0,
    cost_cents INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account, bot_id, day_key)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS local_bot_sites (
    account TEXT NOT NULL,
    bot_id TEXT NOT NULL,
    origin TEXT NOT NULL,
    mode TEXT NOT NULL DEFAULT 'my_sites',
    status TEXT NOT NULL DEFAULT 'never_signed_in',
    click_allowed INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (account, bot_id, origin)
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS local_finished_queue_entries (
    account TEXT NOT NULL,
    entry_id TEXT NOT NULL,
    finished_at INTEGER NOT NULL,
    PRIMARY KEY (account, entry_id)
) WITHOUT ROWID;

ALTER TABLE bots ADD COLUMN default_device_id TEXT;
ALTER TABLE bots ADD COLUMN card_version INTEGER NOT NULL DEFAULT 1;
