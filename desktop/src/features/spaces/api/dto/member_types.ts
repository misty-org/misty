import type { AvatarDecoration } from "@/shared/lib/avatar_decoration";
import type { SpaceRole } from "./common";

export type AgentAvatar =
  | { kind: "preset"; preset_id: string; accent: string }
  | { kind: "upload"; asset_id: string; version: number };

export interface SpaceMember {
  space_id: string;
  user_id: string;
  name: string;
  email: string;
  role: SpaceRole;
  joined_at: string;
  read_message_seq: number;
  avatar_version?: number;
  portrait_slot?: number | null;
  avatar_decoration?: AvatarDecoration;
  role_ids?: string[];
}
