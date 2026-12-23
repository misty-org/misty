import { errorStatus, type ServerRequest } from "../conversation/conversations_api";
import { hostBotFolderSet } from "../host/host_requests";
import type { BotRecord } from "./bot_identity";

/** The account event that says one of the owner's Bots changed. */
export const botTopic = "bot";

export interface ServerBot {
  id: string;
  home_device_id: string;
  name: string;
  avatar: string;
  /** The Bot's one conversation. Its turns are read like any other's. */
  thread_id: string;
  provider: string;
  model: string;
  instructions: string;
  revision: number;
  archived_at?: string | null;
  created_at: string;
  updated_at: string;
}

const bots = "/me/bots";
const put = (body: unknown) => ({ method: "PUT", body: JSON.stringify(body) });

/** Every Bot of the owner, deleted ones with the time they were deleted. */
export async function listServerBots(request: ServerRequest): Promise<ServerBot[]> {
  return (await request<{ bots?: ServerBot[] }>(bots)).bots ?? [];
}

const fieldsOf = (bot: BotRecord) => ({
  id: bot.botId,
  home_device_id: bot.deviceId,
  name: bot.name,
  avatar: bot.avatar ?? "",
  thread_id: bot.sessionId,
  provider: bot.provider,
  model: bot.model,
  instructions: bot.instructions,
});

/** Tries again with the newest revision when another device changed the Bot in between. */
async function write(request: ServerRequest, id: string, body: (row?: ServerBot) => unknown) {
  for (let attempt = 0; ; attempt++) {
    const row = (await listServerBots(request)).find((item) => item.id === id);
    try {
      return await request<ServerBot>(bots, put(body(row)));
    } catch (error) {
      if (errorStatus(error) !== 409 || attempt === 2) throw error;
    }
  }
}

/** Saves a Bot for all of the owner's devices. The folder it works in stays on its computer. */
export const saveServerBot = (request: ServerRequest, bot: BotRecord): Promise<ServerBot> =>
  write(request, bot.botId, (row) => ({
    ...fieldsOf(bot),
    expected_revision: row?.revision ?? 0,
    archived: false,
  }));

/** Saves a Bot the owner changed. The folder it works in goes to its computer, which has to be awake for that. */
export async function saveBot(
  request: ServerRequest,
  bot: BotRecord,
  before?: BotRecord,
): Promise<void> {
  const folder = bot.locationOverride || null;
  const had = before?.deviceId === bot.deviceId ? before.locationOverride || null : null;
  if (folder !== had) await hostBotFolderSet(bot.deviceId, bot.sessionId, folder);
  await saveServerBot(request, bot);
}

export async function deleteServerBot(request: ServerRequest, bot: BotRecord): Promise<void> {
  await write(request, bot.botId, (row) => ({
    ...fieldsOf(bot),
    expected_revision: row?.revision ?? 0,
    archived: true,
  }));
}

const time = (iso?: string) => Date.parse(iso ?? "") || Date.now();

export const recordOfServerBot = (
  row: ServerBot,
  account: string,
  known?: Pick<BotRecord, "deviceId" | "deviceName" | "locationOverride">,
): BotRecord => {
  const same = known?.deviceId === row.home_device_id ? known : undefined;
  return {
    botId: row.id,
    account,
    name: row.name,
    avatar: row.avatar || null,
    deviceId: row.home_device_id,
    deviceName: same?.deviceName || row.home_device_id,
    locationOverride: same?.locationOverride ?? null,
    provider: row.provider,
    model: row.model,
    instructions: row.instructions,
    sessionId: row.thread_id,
    archived: Boolean(row.archived_at),
    createdAt: time(row.created_at),
    updatedAt: time(row.updated_at),
  };
};

export type OwnerBotMentionStatus = "pending" | "draft_ready" | "published" | "dismissed";

/** Someone's message in a Space that named the owner's Bot. Its reply is private until the owner publishes it. */
export interface OwnerBotMention {
  id: string;
  server_id: string;
  owner_user_id: string;
  bot_id: string;
  space_id: string;
  conversation_id?: string;
  source_message_id: string;
  status: OwnerBotMentionStatus;
  draft_body: string;
  published_message_id?: string;
  revision: number;
  created_at: string;
  updated_at: string;
}

export const mentionStates: Record<
  OwnerBotMentionStatus,
  { label: string; tone?: "green" | "amber" }
> = {
  pending: { label: "Needs a reply" },
  draft_ready: { label: "Draft ready", tone: "amber" },
  published: { label: "Published", tone: "green" },
  dismissed: { label: "Dismissed" },
};

const mentions = (botId: string, id = "", then = "") =>
  `${bots}/${encodeURIComponent(botId)}/mentions${id && `/${encodeURIComponent(id)}`}${then}`;
const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

/** Records that the owner named their Bot in a Space. Nothing is posted there. */
export const createSpaceBotMention = (
  request: ServerRequest,
  input: {
    spaceId: string;
    messageId: string;
    botId: string;
    conversationId?: string;
    id?: string;
  },
): Promise<{ mention: OwnerBotMention; created: boolean }> =>
  request(
    `/spaces/${encodeURIComponent(input.spaceId)}/messages/${encodeURIComponent(input.messageId)}/bot-mentions`,
    send("POST", {
      id: input.id,
      bot_id: input.botId,
      conversation_id: input.conversationId ?? "",
    }),
  );

export async function listOwnerBotMentions(
  request: ServerRequest,
  botId: string,
): Promise<OwnerBotMention[]> {
  return (await request<{ mentions?: OwnerBotMention[] }>(mentions(botId))).mentions ?? [];
}

export const updateOwnerBotMention = (
  request: ServerRequest,
  input: {
    botId: string;
    mentionId: string;
    status?: Exclude<OwnerBotMentionStatus, "published">;
    draftBody?: string;
    expectedRevision?: number;
  },
): Promise<OwnerBotMention> =>
  request(
    mentions(input.botId, input.mentionId),
    send("PATCH", {
      status: input.status,
      draft_body: input.draftBody,
      expected_revision: input.expectedRevision ?? 0,
    }),
  );

/** Posts the reply the owner approved in the Space. */
export const publishOwnerBotMention = (
  request: ServerRequest,
  input: { botId: string; mentionId: string; body?: string; clientNonce?: string },
): Promise<{ mention: OwnerBotMention; message: unknown }> =>
  request(
    mentions(input.botId, input.mentionId, "/publish"),
    send("POST", { body: input.body, client_nonce: input.clientNonce }),
  );
