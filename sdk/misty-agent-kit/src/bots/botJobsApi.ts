import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import type {
  BotApprovalQuestion,
  BotDailyUsage,
  BotDoneWhenItem,
  BotJobOriginKind,
  BotJobRecord,
  BotJobReport,
  BotJobState,
  BotQuestionState,
  BotRecordedFact,
} from "./botJobTypes";
import { wireOf, wireText } from "@misty/core/wireFields";
import { botJobOf, botQuestionOf, botUsageOf } from "./botWire";

export interface BotAuditLogEntry {
  id: string;
  bot_id: string;
  job_id: string;
  device_id: string;
  event_kind: string;
  summary: string;
  details: Record<string, unknown>;
  created_at: string;
}

export interface CreateBotJobInput {
  id?: string;
  session_id: string;
  device_id: string;
  queue_entry_id?: string;
  card_version: number;
  title: string;
  plan?: string[];
  done_when?: BotDoneWhenItem[];
  parent_job_id?: string;
  origin_kind?: BotJobOriginKind;
  origin_bot_id?: string;
}

export interface UpdateBotJobInput {
  state?: BotJobState;
  title?: string;
  plan?: string[];
  done_when?: BotDoneWhenItem[];
  report?: BotJobReport | null;
  recorded_facts?: BotRecordedFact[];
  taint_private?: boolean;
  taint_outside?: boolean;
  taint_sources?: string[];
  working_seconds?: number;
  cost_cents?: number;
  stuck_turns?: number;
  stop_reason?: string;
}

export interface AnswerBotQuestionInput {
  decision: Exclude<BotQuestionState, "pending">;
  device_id?: string;
  answer_signature?: string;
  signed_payload?: Record<string, unknown>;
}

export interface MoveQueueEntryInput {
  target_device_id: string;
  args: string;
  proof: string;
}

function auditLogEntryOf(value: unknown): BotAuditLogEntry {
  const raw = wireOf(value);
  return {
    id: wireText(raw.id),
    bot_id: wireText(raw.bot_id),
    job_id: wireText(raw.job_id),
    device_id: wireText(raw.device_id),
    event_kind: wireText(raw.event_kind),
    summary: wireText(raw.summary),
    details: wireOf(raw.details_json ?? raw.details),
    created_at: wireText(raw.created_at),
  };
}

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

function buildQuery(params: Record<string, string | number | boolean | undefined> = {}): string {
  const parts = Object.entries(params)
    .filter(([, value]) => value !== undefined && value !== "" && value !== false)
    .map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

const botJobsPath = (botId: string, jobId?: string) =>
  `/me/bots/${encodeURIComponent(botId)}/jobs${jobId ? `/${encodeURIComponent(jobId)}` : ""}`;

export function createBotJobsApi(request: ServerRequest) {
  return {
    listJobs: async (
      botId: string,
      params?: { state?: BotJobState; limit?: number },
    ): Promise<BotJobRecord[]> => {
      const res = await request<{ jobs?: unknown[] }>(
        `${botJobsPath(botId)}${buildQuery({ state: params?.state, limit: params?.limit })}`,
      );
      return (res.jobs ?? []).map(botJobOf);
    },

    getJob: async (botId: string, jobId: string): Promise<BotJobRecord> =>
      botJobOf(await request(botJobsPath(botId, jobId))),

    createJob: async (botId: string, input: CreateBotJobInput): Promise<BotJobRecord> => {
      const { plan, done_when, ...rest } = input;
      return botJobOf(
        await request(
          botJobsPath(botId),
          send("POST", {
            ...rest,
            ...(plan !== undefined ? { plan_json: plan } : {}),
            ...(done_when !== undefined ? { done_when_json: done_when } : {}),
          }),
        ),
      );
    },

    updateJob: async (
      botId: string,
      jobId: string,
      patch: UpdateBotJobInput,
    ): Promise<BotJobRecord> => {
      const { plan, done_when, recorded_facts, report, ...rest } = patch;
      const saved = await request(
        botJobsPath(botId, jobId),
        send("PATCH", {
          ...rest,
          ...(plan !== undefined ? { plan_json: plan } : {}),
          ...(done_when !== undefined ? { done_when_json: done_when } : {}),
          ...(recorded_facts !== undefined ? { recorded_facts_json: recorded_facts } : {}),
          ...(report !== undefined ? { report_json: report } : {}),
        }),
      );
      return botJobOf(saved);
    },

    stopJob: async (botId: string, jobId: string, reason?: string): Promise<BotJobRecord> =>
      botJobOf(
        await request(`${botJobsPath(botId, jobId)}/stop`, send("POST", reason ? { reason } : {})),
      ),

    listQuestions: async (params?: {
      botId?: string;
      jobId?: string;
      state?: BotQuestionState;
    }): Promise<BotApprovalQuestion[]> => {
      const res = await request<{ questions?: unknown[] }>(
        `/me/bots/questions${buildQuery({
          bot_id: params?.botId,
          job_id: params?.jobId,
          state: params?.state,
        })}`,
      );
      return (res.questions ?? []).map(botQuestionOf);
    },

    answerQuestion: async (
      questionId: string,
      input: AnswerBotQuestionInput,
    ): Promise<BotApprovalQuestion> =>
      botQuestionOf(
        await request(
          `/me/bots/questions/${encodeURIComponent(questionId)}/answer`,
          send("POST", input),
        ),
      ),

    getDailyUsage: async (botId: string, dayKey?: string): Promise<BotDailyUsage[]> => {
      const res = await request<{ usage?: BotDailyUsage | BotDailyUsage[] }>(
        `/me/bots/${encodeURIComponent(botId)}/usage${buildQuery({ day: dayKey })}`,
      );
      if (Array.isArray(res.usage)) return res.usage.map(botUsageOf);
      return res.usage ? [botUsageOf(res.usage)] : [];
    },

    listAuditLog: async (
      botId: string,
      params?: { jobId?: string; limit?: number },
    ): Promise<BotAuditLogEntry[]> => {
      const res = await request<{ events?: unknown[] }>(
        `/me/bots/${encodeURIComponent(botId)}/audit-log${buildQuery({
          job_id: params?.jobId,
          limit: params?.limit,
        })}`,
      );
      return (res.events ?? []).map(auditLogEntryOf);
    },

    heartbeatQueueEntry: (entryId: string): Promise<{ ok: boolean; last_sign_of_life?: string }> =>
      request<{ ok: boolean; last_sign_of_life?: string }>(
        `/me/queued-messages/${encodeURIComponent(entryId)}/heartbeat`,
        send("POST", {}),
      ),

    stopWaitingQueueEntry: (entryId: string): Promise<{ ok: boolean }> =>
      request<{ ok: boolean }>(
        `/me/queued-messages/${encodeURIComponent(entryId)}/stop-waiting`,
        send("POST", {}),
      ),

    moveQueueEntry: (entryId: string, input: MoveQueueEntryInput): Promise<{ ok: boolean }> =>
      request<{ ok: boolean }>(
        `/me/queued-messages/${encodeURIComponent(entryId)}/move`,
        send("POST", input),
      ),
  };
}

export type BotJobsApi = ReturnType<typeof createBotJobsApi>;
