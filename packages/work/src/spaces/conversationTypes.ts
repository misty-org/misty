import type { AvatarDecoration } from "./avatarDecoration";
import type { ChannelOverwrite, SpacePermission } from "./roleTypes";
interface SpaceParticipant {
  kind: "person";
  user_id?: string;
  owner_user_id?: string;
  name: string;
  email?: string;
  joined_at: string;
}

export interface SpaceMessageSender {
  kind: "person" | "system";
  user_id?: string;
  run_by_user_id?: string;
  run_by_name?: string;
  display_name: string;
  avatar_version?: number;
  avatar_decoration?: AvatarDecoration;
}

export type ChannelKind = "text" | "voice" | "forum";

export type ForumLayout = "list" | "gallery";

export interface SpaceForumTag {
  id: string;
  conversation_id: string;
  name: string;
  emoji?: string;
  moderated?: boolean;
  position: number;
  created_at: string;
}

export type ChannelAudience = "space" | "direct" | "group";

export interface SpaceConversation {
  id: string;
  kind: ChannelKind;
  audience?: ChannelAudience;
  avatar_version?: number;
  user_limit?: number;
  voice_status?: string;
  is_announcement?: boolean;
  forum_guidelines?: string;
  forum_require_tag?: boolean;
  forum_default_layout?: ForumLayout;
  forum_tags?: SpaceForumTag[];
  archived_at?: string | null;
  archived_by_user_id?: string | null;
  left_user_id?: string | null;
  left_name?: string;
  left_at?: string | null;
  readable?: boolean;
  space_id: string;
  title: string;
  topic?: string;
  created_by_user_id: string;
  participants: SpaceParticipant[];
  unread_count?: number;
  mention_count?: number;
  joined?: boolean;
  member_count?: number;
  last_message_at?: string | null;
  overwrites?: ChannelOverwrite[];
  permissions?: SpacePermission[];
  category_id?: string | null;
  position?: number;
  created_at: string;
  updated_at: string;
}

export interface SpaceChannelCategory {
  id: string;
  space_id: string;
  name: string;
  default: boolean;
  position: number;
  overwrites?: ChannelOverwrite[];
  created_at: string;
  updated_at: string;
}

export type ChannelLinkKind = "url" | "artifact" | "file" | "task";

export interface SpaceChannelLink {
  id: string;
  space_id: string;
  conversation_id?: string;
  kind: ChannelLinkKind;
  label: string;
  url?: string;
  target_id?: string;
  position: number;
  accessible: boolean;
  created_by_user_id?: string;
  created_at: string;
}
