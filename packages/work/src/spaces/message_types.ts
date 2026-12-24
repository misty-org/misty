import type { AvatarDecoration } from "./avatar_decoration";
import type { SpaceMessageSender } from "./conversation_types";

/** A piece of a message's text. */
export type MessageSpan =
  | { type: "text"; text: string }
  | { type: "mention"; user_id: string; label: string }
  | { type: "mention"; agent_id: string; label: string }
  | { type: "mention"; role_id: string; label: string }
  | { type: "link"; label: string; url: string };

export interface MessageAttachment {
  id: string;
  space_id: string;
  message_id?: string;
  file_id: string;
  upload_id: string;
  uploader_user_id: string;
  display_name: string;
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

export interface SpaceMessage {
  seq: number;
  id: string;
  client_nonce?: string;
  local_delivery_state?: "sending" | "failed";
  space_id: string;
  conversation_id?: string;
  sender_user_id: string;
  sender_name: string;
  sender_avatar_version?: number;
  sender_avatar_decoration?: AvatarDecoration;
  sender_kind: "person" | "system";
  sender?: SpaceMessageSender;
  content: MessageSpan[];
  artifacts?: SpaceMessageArtifact[];
  attachments?: MessageAttachment[];
  reactions?: SpaceMessageReaction[];
  reply_to_message_id?: string;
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

export interface SpaceThread {
  root: SpaceMessage;
  reply_count: number;
  last_reply_at: string;
  unread_count: number;
}
