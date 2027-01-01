import type { StorageQuotaDimension } from "./library";
import type { Space, SpaceInvitation } from "@misty/live/spaces/spaceTypes";
export type * from "@misty/live/spaces/spaceTypes";
export type * from "@misty/live/spaces/memberTypes";
export type * from "@misty/live/spaces/conversationTypes";
export type * from "@misty/live/spaces/messageTypes";
export type { SpaceEvent } from "@misty/live/realtime/liveTypes";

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
