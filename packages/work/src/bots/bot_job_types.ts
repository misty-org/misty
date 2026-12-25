export type BotJobState =
  "queued" | "running" | "waiting" | "completed" | "interrupted" | "stopped" | "failed" | "stuck";

export type BotJobOriginKind = "user" | "automation" | "bot" | "mention";

export type BotDoneWhenItem = {
  id: string;
  label: string;
  done: boolean;
  evidence?: string;
};

export type BotRecordedFact = {
  at: string;
  kind:
    | "command"
    | "test"
    | "page_open"
    | "task_write"
    | "calendar_write"
    | "git_diff"
    | "code_review"
    | "skipped"
    | "refused"
    | "search";
  summary: string;
  exit_code?: number;
  passed?: boolean;
  url?: string;
  details?: string;
};

export type BotJobCodeReview = {
  branch: string;
  patch: string;
  base_branch?: string;
  repository_folder?: string;
  pr_title?: string;
  pr_body?: string;
  pr_url?: string;
};

export type BotJobReport = {
  done: string;
  proof: BotRecordedFact[];
  proof_mismatch?: string;
  code_review?: BotJobCodeReview;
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
  bot_id: string;
  job_id: string;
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
 * of those agents asks for can be allowed until it finishes, but never saved on the Bot's card.
 */
export const approvalReach = (action: string): "once" | "run" | "always" =>
  action === "helpers.start" ? "once" : action.startsWith("helpers.") ? "run" : "always";
