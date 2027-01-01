import type { MessageSpan, SpaceMessage } from "./messageTypes";
import type { SpaceRequest } from "@misty/core/request";

export interface ScheduledMessage {
  id: string;
  space_id: string;
  conversation_id?: string;
  thread_root_id?: string;
  user_id: string;
  content: MessageSpan[];
  artifact_ids?: string[];
  attachment_ids?: string[];
  reply_to_message_id?: string;
  silent?: boolean;
  send_at: string;
  status: "pending" | "sent" | "failed" | "cancelled";
  error_text?: string;
  sent_message_id?: string;
  created_at: string;
  updated_at: string;
}

export interface MessageReminder {
  id: string;
  space_id: string;
  conversation_id?: string;
  message_id: string;
  note?: string;
  preview?: string;
  sender_name?: string;
  remind_at: string;
  fired_at?: string | null;
  created_at: string;
}

export interface SavedMessage {
  space_id: string;
  space_name: string;
  conversation_id?: string;
  channel_name: string;
  message_id: string;
  sender_name: string;
  preview: string;
  note?: string;
  created_at: string;
  saved_at: string;
}

export interface UnreadChannelSummary {
  space_id: string;
  space_name: string;
  conversation_id?: string;
  title: string;
  audience: string;
  unread_count: number;
  mention_count: number;
  latest_sender_name?: string;
  latest_preview?: string;
  latest_at?: string;
}

export function createSpaceDueJobsAPI(request: SpaceRequest) {
  return {
    scheduledMessages: (spaceId = "") =>
      request<{ scheduled_messages: ScheduledMessage[] }>(
        `/me/scheduled-messages${spaceId ? `?space_id=${encodeURIComponent(spaceId)}` : ""}`,
      ).then((res) => res.scheduled_messages ?? []),
    scheduleMessage: (input: {
      space_id: string;
      conversation_id?: string;
      thread_root_id?: string;
      content: MessageSpan[];
      artifact_ids?: string[];
      attachment_ids?: string[];
      reply_to_message_id?: string;
      silent?: boolean;
      send_at: string;
    }) =>
      request<ScheduledMessage>("/me/scheduled-messages", {
        method: "POST",
        body: JSON.stringify(input),
      }),
    updateScheduledMessage: (id: string, patch: { content?: MessageSpan[]; send_at?: string }) =>
      request<ScheduledMessage>(`/me/scheduled-messages/${encodeURIComponent(id)}`, {
        method: "PATCH",
        body: JSON.stringify(patch),
      }),
    deleteScheduledMessage: (id: string) =>
      request(`/me/scheduled-messages/${encodeURIComponent(id)}`, { method: "DELETE" }),
    sendScheduledMessageNow: (id: string) =>
      request<{ message: SpaceMessage }>(
        `/me/scheduled-messages/${encodeURIComponent(id)}/send-now`,
        { method: "POST" },
      ),
    reminders: () =>
      request<{ reminders: MessageReminder[] }>("/me/reminders").then((res) => res.reminders ?? []),
    createReminder: (input: {
      space_id: string;
      message_id: string;
      remind_at: string;
      note?: string;
    }) =>
      request<MessageReminder>("/me/reminders", {
        method: "POST",
        body: JSON.stringify(input),
      }),
    deleteReminder: (id: string) =>
      request(`/me/reminders/${encodeURIComponent(id)}`, { method: "DELETE" }),
    markUnreadFromMessage: (spaceId: string, messageId: string) =>
      request(
        `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/unread`,
        { method: "POST" },
      ),
    savedMessages: () =>
      request<{ saved_messages: SavedMessage[] }>("/me/saved-messages").then(
        (res) => res.saved_messages ?? [],
      ),
    saveMessage: (spaceId: string, messageId: string, note = "") =>
      request<SavedMessage>("/me/saved-messages", {
        method: "PUT",
        body: JSON.stringify({ space_id: spaceId, message_id: messageId, note }),
      }),
    unsaveMessage: (messageId: string) =>
      request(`/me/saved-messages/${encodeURIComponent(messageId)}`, { method: "DELETE" }),
    unreadChannels: () =>
      request<{ unread_channels: UnreadChannelSummary[] }>("/me/unread-channels").then(
        (res) => res.unread_channels ?? [],
      ),
  };
}
