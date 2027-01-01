import { pickFreeBotFace } from "@misty-ui/shared/bot-faces";
import { errorStatus, type ServerRequest } from "@misty/live/conversation/conversationsApi";
import type {
  BotCardSpec,
  BotCardVersionRecord,
  BotPermissionMode,
  SignedBotRecord,
} from "./botCardTypes";
import type { BotRecord } from "./botIdentity";
import { botCardVersionOf, signedBotOf } from "./botWire";

/** The account event that says one of the owner's Bots changed. */
export const botTopic = "bot";

export type ServerBot = SignedBotRecord;

export interface SignedBotCardPayload {
  usual_space_id?: string | null;
  permission_mode?: BotPermissionMode;
  daily_minutes_limit?: number;
  daily_usd_limit_cents?: number;
  card?: BotCardSpec;
  card_version?: number;
  card_signature?: string;
  signed_by_device_id?: string;
  is_lead?: boolean;
}

export interface SaveSignedBotInput extends SignedBotCardPayload {
  id: string;
  default_device_id: string | null;
  name: string;
  avatar?: string;
  thread_id: string;
  provider: string;
  model: string;
  instructions: string;
  expected_revision?: number;
  archived?: boolean;
  /** False when the owner confirms a Bot that was stopped, which needs their own signature. */
  requires_reconfirm?: false;
  disabled?: boolean;
}

/** What a card its owner signed says beside itself when the Bot was stopped until then. */
export const confirmed = (bot: { requires_reconfirm: boolean }) =>
  bot.requires_reconfirm ? ({ requires_reconfirm: false, disabled: false } as const) : {};

const botsPath = "/me/bots";
const botPath = (botId: string) => `${botsPath}/${encodeURIComponent(botId)}`;
const put = (body: unknown) => ({ method: "PUT", body: JSON.stringify(body) });
const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

/** Gives each Bot that has no face one of its own, the oldest first, so it is the same on every device. */
export function withOwnFaces(bots: readonly ServerBot[]): ServerBot[] {
  const taken = bots.filter((bot) => !bot.archived_at && bot.avatar).map((bot) => bot.avatar);
  const faces = new Map<string, string>();
  const oldest = (a: ServerBot, b: ServerBot) =>
    a.created_at.localeCompare(b.created_at) || a.id.localeCompare(b.id);
  for (const bot of bots.filter((item) => !item.avatar).sort(oldest)) {
    const face = pickFreeBotFace(bot.id, taken);
    faces.set(bot.id, face);
    if (!bot.archived_at) taken.push(face);
  }
  return bots.map((bot) => ({ ...bot, avatar: bot.avatar || faces.get(bot.id) || "" }));
}

/** Every Bot of the owner, deleted ones with the time they were deleted. */
export async function listServerBots(request: ServerRequest): Promise<ServerBot[]> {
  return withOwnFaces(
    ((await request<{ bots?: unknown[] }>(botsPath)).bots ?? []).map(signedBotOf),
  );
}

/** Reads one signed Bot record from the server. */
export async function getServerBot(request: ServerRequest, botId: string): Promise<ServerBot> {
  return signedBotOf(await request(botPath(botId)));
}

const fieldsOf = (bot: BotRecord, signed?: SignedBotCardPayload) => ({
  id: bot.botId,
  default_device_id: bot.deviceId || null,
  name: bot.name,
  avatar: bot.avatar ?? "",
  thread_id: bot.sessionId,
  provider: bot.provider,
  model: bot.model,
  instructions: bot.instructions,
  ...(signed?.usual_space_id !== undefined ? { usual_space_id: signed.usual_space_id } : {}),
  ...(signed?.permission_mode !== undefined ? { permission_mode: signed.permission_mode } : {}),
  ...(signed?.daily_minutes_limit !== undefined
    ? { daily_minutes_limit: signed.daily_minutes_limit }
    : {}),
  ...(signed?.daily_usd_limit_cents !== undefined
    ? { daily_usd_limit_cents: signed.daily_usd_limit_cents }
    : {}),
  ...(signed?.card !== undefined ? { card_json: signed.card } : {}),
  ...(signed?.card_version !== undefined ? { card_version: signed.card_version } : {}),
  ...(signed?.card_signature !== undefined ? { card_signature: signed.card_signature } : {}),
  ...(signed?.signed_by_device_id !== undefined
    ? { signed_by_device_id: signed.signed_by_device_id }
    : {}),
  ...(signed?.is_lead ? { is_lead: true } : {}),
});

/** Tries again with the newest revision when another device changed the Bot in between. */
async function write(request: ServerRequest, id: string, body: (row?: ServerBot) => unknown) {
  for (let attempt = 0; ; attempt++) {
    const row = (await listServerBots(request)).find((item) => item.id === id);
    try {
      return signedBotOf(await request(botsPath, put(body(row))));
    } catch (error) {
      if (errorStatus(error) !== 409 || attempt === 2) throw error;
    }
  }
}

/** Saves a signed Bot card directly to the server with optimistic concurrency. */
export async function saveSignedBot(
  request: ServerRequest,
  input: SaveSignedBotInput,
): Promise<ServerBot> {
  const { card, ...rest } = input;
  const wire = {
    ...rest,
    ...(card !== undefined ? { card_json: card } : {}),
  };
  if (input.expected_revision !== undefined) {
    return signedBotOf(await request(botsPath, put(wire)));
  }
  return write(request, input.id, (row) => ({
    ...wire,
    expected_revision: row?.revision ?? 0,
  }));
}

/** Saves a Bot for all of the owner's devices. The folder it works in stays on its computer. */
export const saveServerBot = (
  request: ServerRequest,
  bot: BotRecord,
  signed?: SignedBotCardPayload,
): Promise<ServerBot> =>
  write(request, bot.botId, (row) => ({
    ...fieldsOf(bot, signed),
    expected_revision: row?.revision ?? 0,
    archived: false,
  }));

export async function deleteServerBot(request: ServerRequest, bot: BotRecord): Promise<void> {
  await write(request, bot.botId, (row) => ({
    ...fieldsOf(bot),
    expected_revision: row?.revision ?? 0,
    archived: true,
  }));
}

/** Lists monotonic signed Bot card versions kept for rollback/history. */
export async function listCardVersions(
  request: ServerRequest,
  botId: string,
): Promise<BotCardVersionRecord[]> {
  const res = await request<{ versions?: unknown[] }>(`${botPath(botId)}/card-versions`);
  return (res.versions ?? []).map(botCardVersionOf);
}

/** Restores an earlier Bot card version by issuing a new monotonically higher signed card version. */
export async function restoreCardVersion(
  request: ServerRequest,
  botId: string,
  cardVersion: number,
  input: {
    card_json?: BotCardSpec;
    card_signature: string;
    signed_by_device_id: string;
  },
): Promise<ServerBot> {
  return signedBotOf(
    await request(
      `${botPath(botId)}/card-versions/${encodeURIComponent(String(cardVersion))}/restore`,
      send("POST", input),
    ),
  );
}

const time = (iso?: string) => Date.parse(iso ?? "") || Date.now();

export const recordOfServerBot = (
  row: ServerBot,
  account: string,
  known?: Pick<BotRecord, "deviceId" | "deviceName" | "locationOverride">,
): BotRecord => {
  const defaultDeviceId = row.default_device_id ?? null;
  const same = defaultDeviceId && known?.deviceId === defaultDeviceId ? known : undefined;
  return {
    botId: row.id,
    account,
    name: row.name,
    avatar: row.avatar || null,
    deviceId: defaultDeviceId,
    deviceName: same?.deviceName || defaultDeviceId || "",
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
  `${botPath(botId)}/mentions${id && `/${encodeURIComponent(id)}`}${then}`;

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
