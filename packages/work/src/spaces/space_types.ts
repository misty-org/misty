import type { AvatarDecoration } from "./avatar_decoration";
import type { SpaceRole } from "./member_types";
import type { SpacePermission } from "./role_types";

export interface Space {
  general_channel_name?: string;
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

export interface CreateSpaceRequest {
  name: string;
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
  expires_at: string;
}
