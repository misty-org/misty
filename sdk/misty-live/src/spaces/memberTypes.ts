import type { AvatarDecoration } from "./avatarDecoration";

export type SpaceRole = "owner" | "member";

export interface SpaceMember {
  space_id: string;
  user_id: string;
  name: string;
  username?: string;
  display_name?: string;
  nickname?: string;
  about_me?: string;
  pronouns?: string;
  email: string;
  role: SpaceRole;
  joined_at: string;
  read_message_seq: number;
  avatar_version?: number;
  space_avatar_version?: number;
  banner_version?: number;
  portrait_slot?: number | null;
  avatar_decoration?: AvatarDecoration;
  timed_out_until?: string | null;
  role_ids?: string[];
}
