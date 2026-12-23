import { apiRequest } from "@/api/client/request";

export type OwnerBotMentionStatus = "pending" | "draft_ready" | "published" | "dismissed";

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

/**
 * Records an owner-only Bot @mention in a Space chat.
 * Private by default: never auto-posts a reply to the Space.
 */
export async function createSpaceBotMention(input: {
  spaceId: string;
  messageId: string;
  botId: string;
  conversationId?: string;
  id?: string;
}): Promise<{ mention: OwnerBotMention; created: boolean }> {
  return apiRequest(
    `/spaces/${encodeURIComponent(input.spaceId)}/messages/${encodeURIComponent(input.messageId)}/bot-mentions`,
    {
      method: "POST",
      body: JSON.stringify({
        id: input.id,
        bot_id: input.botId,
        conversation_id: input.conversationId ?? "",
      }),
    },
  );
}

export async function listOwnerBotMentions(botId: string): Promise<OwnerBotMention[]> {
  const data = await apiRequest<{ mentions: OwnerBotMention[] }>(
    `/me/bots/${encodeURIComponent(botId)}/mentions`,
  );
  return data.mentions ?? [];
}

export async function updateOwnerBotMention(input: {
  botId: string;
  mentionId: string;
  status?: Exclude<OwnerBotMentionStatus, "published">;
  draftBody?: string;
  expectedRevision?: number;
}): Promise<OwnerBotMention> {
  return apiRequest(
    `/me/bots/${encodeURIComponent(input.botId)}/mentions/${encodeURIComponent(input.mentionId)}`,
    {
      method: "PATCH",
      body: JSON.stringify({
        status: input.status,
        draft_body: input.draftBody,
        expected_revision: input.expectedRevision ?? 0,
      }),
    },
  );
}

/**
 * Publishes an owner-reviewed Bot draft reply back into the Space chat.
 */
export async function publishOwnerBotMention(input: {
  botId: string;
  mentionId: string;
  body?: string;
  clientNonce?: string;
}): Promise<{ mention: OwnerBotMention; message: unknown }> {
  return apiRequest(
    `/me/bots/${encodeURIComponent(input.botId)}/mentions/${encodeURIComponent(input.mentionId)}/publish`,
    {
      method: "POST",
      body: JSON.stringify({
        body: input.body,
        client_nonce: input.clientNonce,
      }),
    },
  );
}
