import type { AvatarDecoration } from "@/shared/lib/avatar_decoration";
import type { ChannelOverwrite, SpacePermission } from "./role_types";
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

export type ChannelKind = "text" | "voice";

export type ChannelAudience = "space" | "direct" | "group";

export interface SpaceConversation {
  id: string;
  kind: ChannelKind;
  audience?: ChannelAudience;
  left_user_id?: string | null;
  left_name?: string;
  left_at?: string | null;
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
