import type { AvatarDecoration } from "./avatarDecoration";
import type { SpaceRole } from "./memberTypes";
import type { SpacePermission } from "./roleTypes";

export interface Space {
  general_channel_name?: string;
  general_channel_topic?: string;
  id: string;
  security_domain_id?: string;
  owner_user_id: string;
  name: string;
  role: SpaceRole;
  member_count: number;
  pending_count: number;
  is_shared: boolean;
  avatar_version?: number;
  avatar_decoration?: AvatarDecoration;
  trash_retention_days?: number;
  permissions?: SpacePermission[];
  created_at: string;
  updated_at: string;
}

export interface SpaceInvitation {
  id: string;
  space_id: string;
  space_name: string;
  invited_user_id?: string;
  invited_user_name?: string;
  invited_email: string;
  by_account?: boolean;
  invited_by_user_id: string;
  inviter_name?: string;
  link?: string;
  expires_at: string;
  created_at: string;
}

export type SpaceTemplateId = "" | "engineering" | "product" | "design" | "small_team";

export interface CreateSpaceRequest {
  name: string;
  template?: SpaceTemplateId;
}

export interface SpacePerson {
  user_id: string;
  name: string;
  email: string;
}

export interface CreateSpaceResult {
  space: Space;
}

export interface SpaceInvitationPreview {
  space_name: string;
  inviter_name: string;
  invited_email: string;
  member_count?: number;
  channel_count?: number;
  expires_at: string;
}
