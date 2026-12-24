import type { ServerRequest } from "../conversation/conversations_api";
import type {
  BotExchangeKind,
  BotExchangeRecord,
  BotExchangeState,
  BotGroupMessageRecord,
  BotGroupRecord,
} from "./bot_exchange_types";
import { botExchangeOf, botGroupMessageOf, botGroupOf } from "./bot_wire";

export interface AskBotInput {
  from_bot_id: string;
  to_bot_id: string;
  question: string;
  from_job_id?: string;
}

export interface DelegateToBotInput {
  from_bot_id: string;
  to_bot_id: string;
  prompt: string;
  space_ids?: string[];
  from_job_id?: string;
  device_id?: string;
}

export interface CreateBotGroupInput {
  name: string;
  bot_ids: string[];
}

export interface UpdateBotGroupInput {
  name?: string;
  bot_ids?: string[];
  expected_revision: number;
}

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

function buildQuery(params: Record<string, string | number | boolean | undefined> = {}): string {
  const parts = Object.entries(params)
    .filter(([, value]) => value !== undefined && value !== "" && value !== false)
    .map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

const exchangesPath = "/me/bots/exchanges";
const groupsPath = "/me/bot-groups";

export function createBotExchangesApi(request: ServerRequest) {
  return {
    listExchanges: async (params?: {
      botId?: string;
      kind?: BotExchangeKind;
      state?: BotExchangeState;
      limit?: number;
    }): Promise<BotExchangeRecord[]> => {
      const res = await request<{ exchanges?: unknown[] }>(
        `${exchangesPath}${buildQuery({
          bot_id: params?.botId,
          kind: params?.kind,
          state: params?.state,
          limit: params?.limit,
        })}`,
      );
      return (res.exchanges ?? []).map(botExchangeOf);
    },

    getExchange: async (exchangeId: string): Promise<BotExchangeRecord> =>
      botExchangeOf(await request(`${exchangesPath}/${encodeURIComponent(exchangeId)}`)),

    askBot: async (input: AskBotInput): Promise<BotExchangeRecord> =>
      botExchangeOf(
        await request(
          `${exchangesPath}/ask`,
          send("POST", {
            kind: "ask",
            from_bot_id: input.from_bot_id,
            to_bot_id: input.to_bot_id,
            request_text: input.question,
            ...(input.from_job_id ? { from_job_id: input.from_job_id } : {}),
          }),
        ),
      ),

    delegateToBot: async (input: DelegateToBotInput): Promise<BotExchangeRecord> =>
      botExchangeOf(
        await request(
          `${exchangesPath}/delegate`,
          send("POST", {
            kind: "delegate",
            from_bot_id: input.from_bot_id,
            to_bot_id: input.to_bot_id,
            request_text: input.prompt,
            ...(input.from_job_id ? { from_job_id: input.from_job_id } : {}),
            ...(input.device_id ? { device_id: input.device_id } : {}),
          }),
        ),
      ),

    cancelExchange: async (exchangeId: string): Promise<BotExchangeRecord> =>
      botExchangeOf(
        await request(
          `${exchangesPath}/${encodeURIComponent(exchangeId)}/cancel`,
          send("POST", {}),
        ),
      ),

    listGroups: async (): Promise<BotGroupRecord[]> => {
      const res = await request<{ groups?: unknown[] }>(groupsPath);
      return (res.groups ?? []).map(botGroupOf);
    },

    getGroup: async (groupId: string): Promise<BotGroupRecord> =>
      botGroupOf(await request(`${groupsPath}/${encodeURIComponent(groupId)}`)),

    createGroup: async (input: CreateBotGroupInput): Promise<BotGroupRecord> =>
      botGroupOf(await request(groupsPath, send("POST", input))),

    updateGroup: async (groupId: string, input: UpdateBotGroupInput): Promise<BotGroupRecord> =>
      botGroupOf(
        await request(`${groupsPath}/${encodeURIComponent(groupId)}`, send("PATCH", input)),
      ),

    archiveGroup: async (groupId: string, expectedRevision: number): Promise<BotGroupRecord> =>
      botGroupOf(
        await request(
          `${groupsPath}/${encodeURIComponent(groupId)}/archive`,
          send("POST", { expected_revision: expectedRevision }),
        ),
      ),

    listGroupMessages: async (
      groupId: string,
      params?: { before?: string; limit?: number },
    ): Promise<BotGroupMessageRecord[]> => {
      const res = await request<{ messages?: unknown[] }>(
        `${groupsPath}/${encodeURIComponent(groupId)}/messages${buildQuery({
          before: params?.before,
          limit: params?.limit,
        })}`,
      );
      return (res.messages ?? []).map(botGroupMessageOf);
    },

    sendGroupMessage: async (
      groupId: string,
      input: { body: string; target_bot_id?: string },
    ): Promise<BotGroupMessageRecord> =>
      botGroupMessageOf(
        await request(`${groupsPath}/${encodeURIComponent(groupId)}/messages`, send("POST", input)),
      ),
  };
}

export type BotExchangesApi = ReturnType<typeof createBotExchangesApi>;
