import { startingBotCard } from "@misty/agent-kit/bots/botCardWords";
import type { BotCardSpec } from "@misty/agent-kit/bots/botCardTypes";
import type { BotApprovalQuestion, BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import type { StoredBotRecord } from "@features/agents/sessions";
import type { Computers } from "./useComputers";

export function makeBot(
  more: Partial<Omit<StoredBotRecord, "card">> & { card?: Partial<BotCardSpec> } = {},
): StoredBotRecord {
  const { card: cardChange, ...rest } = more;
  const card = {
    ...startingBotCard,
    job: "Check CI",
    provider: "claude",
    default_device_id: "mini",
    ...cardChange,
  };
  return {
    botId: "b1",
    account: "me",
    name: "Scout",
    avatar: null,
    deviceId: card.default_device_id,
    deviceName: "Mac mini",
    locationOverride: null,
    provider: card.provider,
    model: card.model,
    instructions: card.job,
    sessionId: "chat_first",
    archived: false,
    createdAt: 1,
    updatedAt: 1,
    defaultDeviceId: card.default_device_id,
    usualSpaceId: null,
    permissionMode: card.permission_mode,
    dailyMinutesLimit: card.daily_minutes_limit,
    dailyUsdLimitCents: card.daily_usd_limit_cents,
    cardVersion: 1,
    card,
    cardSignature: "sig",
    signedByDeviceId: "mini",
    signedAt: null,
    requiresReconfirm: false,
    disabledAt: null,
    revision: 1,
    ...rest,
  } as StoredBotRecord;
}

export const makeComputer = (
  device_id: string,
  more: Partial<TrustedDeviceRecord> = {},
): TrustedDeviceRecord => ({
  device_id,
  name: "Mac mini",
  platform: "macos",
  main: false,
  remote_control: true,
  online: true,
  host_online: true,
  confirmed_at: "2026-12-01T00:00:00Z",
  confirmed_by_device_id: device_id,
  user_present_jkt: "j1",
  background_jkt: "j2",
  capabilities: {
    providers: { claude: { installed: true, signed_in: true } },
    workspace_ids: [],
    browser_available: true,
    command_lock: "macos_seatbelt",
    biometric_step_up: true,
    misty_version: "1.0.0",
    supported_ops: [],
  },
  revoked_at: null,
  last_seen_at: "2026-12-26T10:00:00Z",
  ...more,
});

/** The owner's computers, with this window on the first one unless told otherwise. */
export const makeComputers = (
  computers: TrustedDeviceRecord[] = [makeComputer("mini")],
  currentId = computers[0]?.device_id ?? "",
): Computers => ({ computers, loaded: true, currentId });

export function makeJob(more: Partial<BotJobRecord> = {}): BotJobRecord {
  return {
    id: "queued_m1",
    bot_id: "b1",
    session_id: "chat_first",
    device_id: "mini",
    queue_entry_id: "m1",
    state: "completed",
    card_version: 1,
    title: "Fix the tests",
    plan: [],
    done_when: [],
    report: null,
    recorded_facts: [],
    taint_private: false,
    taint_outside: false,
    taint_sources: [],
    working_seconds: 125,
    cost_cents: 42,
    stuck_turns: 0,
    parent_job_id: "",
    origin_kind: "user",
    origin_bot_id: "",
    stop_reason: "",
    started_at: "2026-12-26T10:00:00Z",
    last_heartbeat_at: null,
    finished_at: "2026-12-26T10:02:05Z",
    created_at: "2026-12-26T10:00:00Z",
    updated_at: "2026-12-26T10:02:05Z",
    ...more,
  };
}

export const makeQuestion = (more: Partial<BotApprovalQuestion> = {}): BotApprovalQuestion => ({
  id: "q1",
  job_id: "queued_m1",
  run_id: "queued_m1",
  bot_id: "b1",
  session_id: "chat_first",
  page: "work",
  rule: "",
  space_id: "",
  from: [],
  kind: "approval",
  action: "git.push",
  summary: "Push fix-tests to shop",
  details: {},
  taint_sources: [],
  audience: "",
  target_version: 0,
  state: "pending",
  answered_by_device_id: "",
  expires_at: "2099-01-01T00:00:00Z",
  created_at: "2026-12-26T10:00:00Z",
  answered_at: null,
  ...more,
});
