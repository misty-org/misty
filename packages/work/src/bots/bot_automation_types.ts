export type BotAutomationRecord = {
  id: string;
  bot_id: string;
  device_id: string;
  name: string;
  cron_expr: string;
  timezone: string;
  enabled: boolean;
  prompt: string;
  script_text: string;
  script_tools: string[];
  script_sha256: string;
  script_approved_sha256: string;
  script_approved_by_device_id: string;
  pending_script_text: string;
  pending_script_sha256: string;
  time_limit_seconds: number;
  creator_kind: "owner" | "bot";
  card_version: number;
  last_claimed_time: string | null;
  next_run_at: string | null;
  late_after: string | null;
  last_run_at: string | null;
  last_result: string;
  consecutive_failures: number;
  quiet_streak: number;
  revision: number;
  deleted_at: string | null;
  created_at: string;
  updated_at: string;
};

export type BotAutomationRunRecord = {
  id: string;
  automation_id: string;
  bot_id: string;
  device_id: string;
  scheduled_for: string;
  job_id: string;
  /** One that waits is a "Run now" the Bot's computer hasn't come for yet. */
  state: "waiting" | "running" | "quiet" | "woke_bot" | "completed" | "failed" | "skipped";
  missed_count: number;
  stdout_excerpt: string;
  error_text: string;
  started_at: string;
  finished_at: string | null;
};

/** What a person reads about how a run went. */
export const automationRunWords: Record<BotAutomationRunRecord["state"], string> = {
  waiting: "Waiting",
  running: "Working",
  quiet: "Nothing new",
  woke_bot: "Told you",
  completed: "Done",
  failed: "Failed",
  skipped: "Skipped",
};
