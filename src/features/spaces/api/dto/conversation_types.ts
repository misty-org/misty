import type { AvatarDecoration } from "@/shared/lib/avatar_decoration";
import type { ChannelOverwrite, SpacePermission } from "./role_types";
interface SpaceParticipant {
  kind: "person" | "agent";
  user_id?: string;
  agent_id?: string;
  owner_user_id?: string;
  name: string;
  email?: string;
  avatar?: AgentAvatar;
  joined_at: string;
}

export interface SpaceMessageSender {
  kind: "person" | "agent" | "system";
  user_id?: string;
  agent_id?: string;
  run_by_user_id?: string;
  run_by_name?: string;
  display_name: string;
  avatar_version?: number;
  avatar_decoration?: AvatarDecoration;
}

export type ChannelKind = "text" | "voice" | "agent";

export type ChannelAudience = "space" | "single" | "direct";

export type AgentUnavailable = "removed" | "private";

export type ChannelMode = "group" | "direct" | "multi" | "single" | "voice";

export interface SpaceConversation {
  id: string;
  kind: ChannelKind;
  audience?: ChannelAudience;
  left_user_id?: string | null;
  left_name?: string;
  left_at?: string | null;
  agent_id?: string | null;
  agent_unavailable?: AgentUnavailable;
  project_id?: string | null;
  project_name?: string;
  project_member?: boolean;
  readable?: boolean;
  space_id: string;
  title: string;
  created_by_user_id: string;
  participants: SpaceParticipant[];
  unread_count?: number;
  overwrites?: ChannelOverwrite[];
  permissions?: SpacePermission[];
  category_id?: string | null;
  position?: number;
  is_orchestrator?: boolean;
  archived_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface SpaceChannelCategory {
  id: string;
  space_id: string;
  name: string;
  default: boolean;
  position: number;
  created_at: string;
  updated_at: string;
}
import type { AgentAvatar } from "./member_types";
