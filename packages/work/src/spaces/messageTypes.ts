import type { AvatarDecoration } from "./avatarDecoration";
import type { SpaceMessageSender } from "./conversationTypes";

/** A piece of a message's text. */
export type MessageSpan =
  | { type: "text"; text: string }
  | { type: "mention"; user_id: string; label: string }
  | { type: "mention"; agent_id: string; label: string }
  | { type: "mention"; role_id: string; label: string }
  | { type: "mention"; label: "everyone" | "channel" | "here" }
  | { type: "link"; label: string; url: string };

export interface MessageAttachment {
  id: string;
  space_id: string;
  message_id?: string;
  file_id: string;
  upload_id: string;
  uploader_user_id: string;
  display_name: string;
  alt_text?: string;
  spoiler?: boolean;
  duration_ms?: number;
  waveform?: number[];
  transcript?: string;
  mime_type?: string;
  size_bytes?: number;
  lifecycle_state: string;
  created_at: string;
}

export interface SpaceMessageArtifact {
  id: string;
  name?: string;
  mime?: string;
  project_id?: string;
  meta?: string;
  size: number;
  current_version: number;
}

export interface ForwardedMessage {
  message_id?: string;
  conversation_id?: string;
  channel_name?: string;
  sender_name: string;
  preview: string;
  created_at?: string;
  source_accessible: boolean;
}

export interface MessageReference {
  message_id: string;
  space_id: string;
  conversation_id?: string;
  channel_name: string;
  sender_name: string;
  preview: string;
  created_at: string;
}

export interface ReactionUser {
  user_id: string;
  username: string;
  avatar_version?: number;
}

export interface SpacePollOption {
  id: string;
  position: number;
  label: string;
  vote_count: number;
  voted_by_me?: boolean;
}

export interface SpacePoll {
  id: string;
  space_id: string;
  conversation_id?: string;
  message_id: string;
  question: string;
  allow_multiple: boolean;
  ends_at?: string;
  closed_at?: string;
  closed: boolean;
  total_votes: number;
  voter_count: number;
  created_by_user_id?: string;
  created_at: string;
  options: SpacePollOption[];
}

export interface SpaceCalendarEvent {
  id: string;
  space_id: string;
  conversation_id?: string;
  message_id?: string;
  title: string;
  description?: string;
  location?: string;
  starts_at: string;
  ends_at?: string;
  created_by_user_id?: string;
  created_at: string;
  going_count: number;
  maybe_count: number;
  declined_count: number;
  my_status?: "going" | "maybe" | "declined" | "";
}

export interface SpaceAnalyticsDaily {
  date: string;
  count: number;
}

export interface SpaceAnalyticsChannel {
  conversation_id: string;
  title: string;
  message_count: number;
  unique_senders: number;
}

export interface SpaceAnalytics {
  member_count: number;
  active_senders_7d: number;
  active_senders_30d: number;
  messages_7d: number;
  messages_30d: number;
  daily_messages: SpaceAnalyticsDaily[];
  busy_channels: SpaceAnalyticsChannel[];
}

export interface SpaceMessage {
  seq: number;
  id: string;
  client_nonce?: string;
  local_delivery_state?: "sending" | "failed";
  space_id: string;
  conversation_id?: string;
  conversation_audience?: "space" | "private" | "direct" | "group";
  sender_user_id: string;
  sender_name: string;
  sender_avatar_version?: number;
  sender_avatar_decoration?: AvatarDecoration;
  sender_kind: "person" | "system";
  system_kind?: string;
  sender?: SpaceMessageSender;
  content: MessageSpan[];
  artifacts?: SpaceMessageArtifact[];
  attachments?: MessageAttachment[];
  reactions?: SpaceMessageReaction[];
  reply_to_message_id?: string;
  reply_to_sender_user_id?: string;
  forwarded?: ForwardedMessage;
  poll?: SpacePoll;
  event?: SpaceCalendarEvent;
  silent?: boolean;
  reply_notify?: boolean;
  thread_root_id?: string;
  reply_count?: number;
  last_reply_at?: string;
  edited_at?: string;
  origin?: {
    kind?: string;
    author_name?: string;
    author_avatar_url?: string;
    [key: string]: unknown;
  };
  created_at: string;
}

export interface SpaceMessageReaction {
  emoji: string;
  count: number;
  reacted_by_me?: boolean;
}

export type SpaceThreadState = "open" | "closed" | "locked";

export interface SpaceThread {
  root: SpaceMessage;
  name?: string;
  state?: SpaceThreadState;
  is_private?: boolean;
  auto_close_hours?: number;
  closed_by_user_id?: string;
  closed_at?: string;
  following?: boolean;
  muted?: boolean;
  member_user_ids?: string[];
  tag_ids?: string[];
  reply_count: number;
  last_reply_at: string;
  unread_count: number;
}
