export type BotJobState =
  "queued" | "running" | "waiting" | "completed" | "interrupted" | "stopped" | "failed" | "stuck";

export type BotJobOriginKind = "user" | "automation" | "bot" | "mention";

export type BotDoneWhenItem = {
  id: string;
  label: string;
  done: boolean;
  evidence?: string;
  /** The recorded facts that prove it. */
  facts?: string[];
  /** Why its proof wasn't taken. */
  not_proven?: string;
  /** Why it wasn't done. */
  skipped?: string;
};

export type BotRecordedFact = {
  /** Reports from before 2026-12-28 have none. */
  id?: string;
  at: string;
  kind:
    | "command"
    | "test"
    | "page_open"
    | "task_write"
    | "calendar_write"
    | "git_diff"
    | "skipped"
    | "refused"
    | "search"
    | "agent"
    | "schedule"
    | "bot_proposal"
    | "bot_changed"
    | "sign_in"
    | "install"
    | "action"
    | "read"
    /** A change that was sent and never answered, so it may have happened. */
    | "unanswered";
  summary: string;
  exit_code?: number;
  passed?: boolean;
  url?: string;
  details?: string;
  /** What a card needs beyond the words, by kind: `BotFactData`. */
  data?: Record<string, unknown>;
};

/** What a recorded fact carries for the card the chat shows for it. */
export type BotFactData = {
  agent: {
    run_id: string;
    session_id: string;
    engine_id: string;
    title: string;
    workspace_id: string;
    project: string;
    reason: string;
  };
  schedule: {
    automation_id: string;
    name: string;
    cron_expr: string;
    timezone: string;
    next_run_at: string;
    enabled: boolean;
    created: boolean;
  };
  bot_proposal: { name: string; job: string; why: string };
  bot_changed: {
    bot_id: string;
    changed: { field: "name" | "job" | "manner"; from: string; to: string }[];
    card_version: number;
    previous_card_version: number;
  };
};

/** The facts of one kind, with their data. */
export const factsWith = <Kind extends keyof BotFactData>(
  facts: readonly BotRecordedFact[],
  kind: Kind,
) =>
  facts.flatMap((fact) =>
    fact.kind === kind && fact.data ? [{ fact, data: fact.data as BotFactData[Kind] }] : [],
  );

/** What a job changed in its own copy of a project. */
export type BotJobChange = {
  project_id: string;
  project: string;
  branch: string;
  base_branch: string;
  /** Empty while nothing is committed. */
  commit: string;
  /** Names everything the copy held when this was read. A push says which one its owner saw. */
  tree?: string;
  /** The first 200. */
  files: {
    path: string;
    status: "added" | "changed" | "deleted" | "renamed";
    additions: number;
    deletions: number;
  }[];
  files_total: number;
  additions: number;
  deletions: number;
  pushed: boolean;
  pr_url: string;
};

export type BotJobReport = {
  done: string;
  proof: BotRecordedFact[];
  proof_mismatch?: string;
  /** What the Bot says is done and nothing recorded shows. */
  not_proven?: { claim: string; why: string }[];
  /** The answer couldn't be compared with what was recorded. */
  proof_unchecked?: boolean;
  change?: BotJobChange;
  skipped: Array<{ step: string; reason: string }>;
  needs_you: Array<{ label: string; action_kind: string; target_id?: string; url?: string }>;
  suggested_replies?: Array<{
    id: string;
    space_id: string;
    channel_id: string;
    reply_to_message_id?: string;
    text: string;
    posted?: boolean;
  }>;
  attached_page_ids?: string[];
  working_seconds: number;
  cost_cents: number | null;
};

export type BotJobRecord = {
  id: string;
  bot_id: string;
  session_id: string;
  device_id: string;
  queue_entry_id: string;
  state: BotJobState;
  card_version: number;
  title: string;
  plan: string[];
  done_when: BotDoneWhenItem[];
  report: BotJobReport | null;
  recorded_facts: BotRecordedFact[];
  taint_private: boolean;
  taint_outside: boolean;
  taint_sources: string[];
  working_seconds: number;
  cost_cents: number;
  stuck_turns: number;
  parent_job_id: string;
  origin_kind: BotJobOriginKind;
  origin_bot_id: string;
  stop_reason: string;
  started_at: string | null;
  last_heartbeat_at: string | null;
  finished_at: string | null;
  created_at: string;
  updated_at: string;
};

export type BotQuestionState =
  | "pending"
  | "allowed_once"
  | "allowed_run"
  | "allowed_always"
  | "refused"
  | "timed_out"
  | "canceled";

export type BotApprovalQuestion = {
  id: string;
  /** Empty when an ordinary agent asks. */
  bot_id: string;
  job_id: string;
  run_id: string;
  session_id: string;
  /** The page and the rule of its document that made it ask, when one did. */
  page: string;
  rule: string;
  space_id: string;
  /** The Spaces whose content the action would carry outside. Empty: nothing leaves its Space. */
  from: { space_id: string; name: string; page: string }[];
  kind: "approval" | "sign_in";
  action: string;
  summary: string;
  details: Record<string, unknown>;
  taint_sources: string[];
  audience: string;
  target_version: number;
  state: BotQuestionState;
  answered_by_device_id: string;
  expires_at: string;
  created_at: string;
  answered_at: string | null;
};

export type BotDailyUsage = {
  bot_id: string;
  day_key: string;
  working_seconds: number;
  cost_cents: number;
  updated_at: string;
};

/**
 * How far one answer can reach. Starting agents is asked every time, because each start has its own tasks. What one
 * of those agents asks for can be allowed until it finishes, but never saved on the Bot's card. Trying to start a Bot's
 * own computer again is one try.
 */
export const approvalReach = (action: string): "once" | "run" | "always" =>
  action === "agents.start" || action === "command.install" || action === "screen.start"
    ? "once"
    : action.startsWith("agents.")
      ? "run"
      : "always";
