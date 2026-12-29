import { wireList, wireMaybe, wireNumber, wireOf, wireText, type Wire } from "../wire_fields";
import type { BotAutomationRecord, BotAutomationRunRecord } from "./bot_automation_types";
import type { BotCardSpec, BotCardVersionRecord, SignedBotRecord } from "./bot_card_types";
import type {
  BotExchangeRecord,
  BotGroupMessageRecord,
  BotGroupRecord,
} from "./bot_exchange_types";
import type {
  BotApprovalQuestion,
  BotDailyUsage,
  BotJobRecord,
  BotJobReport,
} from "./bot_job_types";

const texts = (raw: Wire, ...names: string[]) =>
  Object.fromEntries(names.map((name) => [name, wireText(raw[name])]));
const maybes = (raw: Wire, ...names: string[]) =>
  Object.fromEntries(names.map((name) => [name, wireMaybe(raw[name])]));
const numbers = (raw: Wire, ...names: string[]) =>
  Object.fromEntries(names.map((name) => [name, wireNumber(raw[name])]));

/** A Bot's card with every field. What the card itself leaves out comes from the Bot. */
export function botCardOf(value: unknown, bot: Wire = {}): BotCardSpec {
  const card = wireOf(value);
  const from = (name: string) => card[name] ?? bot[name];
  return {
    ...(card as Partial<BotCardSpec>),
    job: wireText(card.job) || wireText(bot.instructions),
    provider: wireText(from("provider")),
    model: wireText(from("model")),
    usual_space_id: wireMaybe(from("usual_space_id")),
    allowed_spaces: wireList(card.allowed_spaces),
    allowed_projects: wireList(card.allowed_projects),
    sites: wireList(card.sites),
    open_web_enabled: card.open_web_enabled === true,
    command_line_enabled: card.command_line_enabled === true,
    allowed_network_hosts: wireList(card.allowed_network_hosts),
    approved_actions: wireList(card.approved_actions),
    permission_mode: (from("permission_mode") ?? "ask") as BotCardSpec["permission_mode"],
    daily_minutes_limit: wireNumber(from("daily_minutes_limit")),
    daily_usd_limit_cents: wireNumber(from("daily_usd_limit_cents")),
    default_device_id: wireMaybe(from("default_device_id")),
    automations_summary: wireList(card.automations_summary),
  };
}

export function signedBotOf(value: unknown): SignedBotRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "avatar", "provider", "model", "instructions", "card_signature"),
    ...texts(raw, "signed_by_device_id"),
    ...maybes(raw, "default_device_id", "usual_space_id", "signed_at"),
    ...maybes(raw, "disabled_at", "archived_at"),
    ...numbers(raw, "daily_minutes_limit", "daily_usd_limit_cents", "card_version", "revision"),
    permission_mode: raw.permission_mode ?? "ask",
    requires_reconfirm: raw.requires_reconfirm === true,
    is_lead: raw.is_lead === true,
    card: botCardOf(raw.card_json ?? raw.card, raw),
  } as SignedBotRecord;
}

export function botCardVersionOf(value: unknown): BotCardVersionRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "card_signature", "signed_by_device_id", "created_at"),
    card: botCardOf(raw.card_json ?? raw.card),
  } as BotCardVersionRecord;
}

/** A finished job's report. The server sends an empty one until there is a report. */
function reportOf(value: unknown): BotJobReport | null {
  const raw = wireOf(value);
  if (Object.keys(raw).length === 0) return null;
  return {
    ...raw,
    done: wireText(raw.done),
    proof: wireList(raw.proof),
    skipped: wireList(raw.skipped),
    needs_you: wireList(raw.needs_you),
    working_seconds: wireNumber(raw.working_seconds),
    cost_cents: typeof raw.cost_cents === "number" ? raw.cost_cents : null,
  } as BotJobReport;
}

export function botJobOf(value: unknown): BotJobRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "queue_entry_id", "title", "parent_job_id", "origin_bot_id", "stop_reason"),
    ...maybes(raw, "started_at", "last_heartbeat_at", "finished_at"),
    ...numbers(raw, "card_version", "working_seconds", "cost_cents", "stuck_turns"),
    plan: wireList(raw.plan_json, raw.plan),
    done_when: wireList(raw.done_when_json, raw.done_when),
    report: reportOf(raw.report_json ?? raw.report),
    recorded_facts: wireList(raw.recorded_facts_json, raw.recorded_facts),
    taint_private: raw.taint_private === true,
    taint_outside: raw.taint_outside === true,
    taint_sources: wireList(raw.taint_sources),
  } as BotJobRecord;
}

export function botQuestionOf(value: unknown): BotApprovalQuestion {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "action", "summary", "audience", "answered_by_device_id", "bot_id", "job_id"),
    ...texts(raw, "run_id", "session_id", "page", "rule", "space_id"),
    from: wireList(raw.from_json, raw.from),
    kind: raw.kind === "sign_in" ? "sign_in" : "approval",
    ...maybes(raw, "answered_at"),
    ...numbers(raw, "target_version"),
    details: wireOf(raw.details_json ?? raw.details),
    taint_sources: wireList(raw.taint_sources),
  } as BotApprovalQuestion;
}

export const botUsageOf = (value: unknown): BotDailyUsage => {
  const raw = wireOf(value);
  return { ...raw, ...numbers(raw, "working_seconds", "cost_cents") } as BotDailyUsage;
};

export function botAutomationOf(value: unknown): BotAutomationRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "script_text", "script_sha256", "script_approved_sha256", "last_result"),
    ...texts(raw, "script_approved_by_device_id", "pending_script_text", "pending_script_sha256"),
    ...maybes(raw, "last_claimed_time", "next_run_at", "late_after", "last_run_at", "deleted_at"),
    ...numbers(raw, "time_limit_seconds", "card_version", "consecutive_failures"),
    ...numbers(raw, "quiet_streak", "revision"),
    prompt: wireText(raw.prompt) || wireText(raw.instructions),
    script_tools: wireList(raw.script_tools_json, raw.script_tools),
  } as BotAutomationRecord;
}

export function botAutomationRunOf(value: unknown): BotAutomationRunRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "job_id", "stdout_excerpt", "error_text"),
    ...maybes(raw, "finished_at"),
    ...numbers(raw, "missed_count"),
  } as BotAutomationRunRecord;
}

export function botExchangeOf(value: unknown): BotExchangeRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "from_job_id", "to_job_id", "device_id", "response", "question_id"),
    ...maybes(raw, "finished_at"),
    ...numbers(raw, "working_seconds", "cost_cents"),
    prompt: wireText(raw.prompt) || wireText(raw.request_text),
    taint_private: raw.taint_private === true,
    taint_outside: raw.taint_outside === true,
    taint_sources: wireList(raw.taint_sources),
  } as BotExchangeRecord;
}

export function botGroupOf(value: unknown): BotGroupRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...maybes(raw, "archived_at"),
    bot_ids: wireList(raw.bot_ids),
  } as BotGroupRecord;
}

export function botGroupMessageOf(value: unknown): BotGroupMessageRecord {
  const raw = wireOf(value);
  return {
    ...raw,
    ...texts(raw, "sender_bot_id", "target_bot_id", "exchange_id", "body"),
  } as BotGroupMessageRecord;
}
