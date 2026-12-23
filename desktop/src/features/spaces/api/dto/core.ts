import type { AvatarDecoration } from "@/shared/lib/avatar_decoration";
import type { MessageSpan } from "./common";
import type { MessageAttachment, StorageQuotaDimension } from "./library";
import type { SpaceMessageSender } from "@misty/work/spaces/conversation_types";
import type { Space, SpaceInvitation } from "@misty/work/spaces/space_types";
export type * from "@misty/work/spaces/space_types";
export type * from "@misty/work/spaces/member_types";
export type * from "@misty/work/spaces/conversation_types";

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
interface SpaceMessageReaction {
  emoji: string;
  count: number;
  reacted_by_me?: boolean;
}

export interface SpaceEvent {
  id: number;
  space_id: string;
  type: string;
  actor_user_id?: string;
  entity_id?: string;
  payload: Record<string, unknown>;
  created_at: string;
}

export interface SpacesSnapshot {
  spaces: Space[];
  invitations: SpaceInvitation[];
  entitlements: {
    plan?: string;
    space_limit: number;
    max_owned_spaces?: number;
    personal_storage_limit_bytes?: number;
    space_storage_limit_bytes?: number;
    personal_ai_limit?: number;
    unlimited_spaces: boolean;
    unlimited_collaborators: boolean;
  };
  owner_storage: {
    used_bytes: number;
    reserved_bytes: number;
    limit_bytes: number;
    remaining_bytes: number;
    over_quota_since?: string;
    cleanup_notice_until?: string;
    personal?: StorageQuotaDimension;
    spaces: Array<{
      space_id: string;
      name: string;
      used_bytes: number;
      reserved_bytes: number;
    }>;
  };
}

export interface SpaceThread {
  root: SpaceMessage;
  reply_count: number;
  last_reply_at: string;
  unread_count: number;
}
