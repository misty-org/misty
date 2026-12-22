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

export interface OwnerBotSchedule {
  id: string;
  server_id: string;
  owner_user_id: string;
  bot_id?: string;
  target_device_id: string;
  target_workspace_id: string;
  name: string;
  payload_blob_id: string;
  schedule_cron: string;
  timezone: string;
  retry_limit: number;
  missed_run_policy: "skip" | "run_once" | "catch_up";
  enabled: boolean;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface OwnerBotScheduleRun {
  id: string;
  workflow_id: string;
  owner_user_id: string;
  occurrence_id: string;
  status: string;
  attempts: number;
  result_blob_id: string;
  error_code: string;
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
  return apiRequest(`/me/bots/${encodeURIComponent(input.botId)}/mentions/${encodeURIComponent(input.mentionId)}`, {
    method: "PATCH",
    body: JSON.stringify({
      status: input.status,
      draft_body: input.draftBody,
      expected_revision: input.expectedRevision ?? 0,
    }),
  });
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

export async function listOwnerBotSchedules(botId: string): Promise<OwnerBotSchedule[]> {
  const data = await apiRequest<{ schedules: OwnerBotSchedule[] }>(
    `/me/bots/${encodeURIComponent(botId)}/schedules`,
  );
  return data.schedules ?? [];
}

export async function upsertOwnerBotSchedule(input: {
  botId: string;
  id: string;
  targetDeviceId: string;
  targetWorkspaceId: string;
  name: string;
  payloadBlobId?: string;
  scheduleCron: string;
  timezone?: string;
  retryLimit?: number;
  missedRunPolicy?: "skip" | "run_once" | "catch_up";
  enabled?: boolean;
  expectedRevision?: number;
}): Promise<OwnerBotSchedule> {
  return apiRequest(`/me/bots/${encodeURIComponent(input.botId)}/schedules`, {
    method: "PUT",
    body: JSON.stringify({
      id: input.id,
      target_device_id: input.targetDeviceId,
      target_workspace_id: input.targetWorkspaceId,
      name: input.name,
      payload_blob_id: input.payloadBlobId ?? "",
      schedule_cron: input.scheduleCron,
      timezone: input.timezone ?? "UTC",
      retry_limit: input.retryLimit ?? 0,
      missed_run_policy: input.missedRunPolicy ?? "skip",
      enabled: input.enabled,
      expected_revision: input.expectedRevision ?? 0,
    }),
  });
}

export async function claimOwnerBotScheduleRun(input: {
  botId: string;
  scheduleId: string;
  id: string;
  occurrenceId: string;
  status?: string;
  resultBlobId?: string;
  errorCode?: string;
}): Promise<{ run: OwnerBotScheduleRun; created: boolean }> {
  return apiRequest(
    `/me/bots/${encodeURIComponent(input.botId)}/schedules/${encodeURIComponent(input.scheduleId)}/claim`,
    {
      method: "POST",
      body: JSON.stringify({
        id: input.id,
        occurrence_id: input.occurrenceId,
        status: input.status ?? "running",
        result_blob_id: input.resultBlobId ?? "",
        error_code: input.errorCode ?? "",
      }),
    },
  );
}
