import type { MessageAttachment } from "@misty/work/spaces/messageTypes";
export type * from "@misty/work/spaces/memberTypes";
export type * from "@misty/work/spaces/conversationTypes";

export type { MessageAttachment } from "@misty/work/spaces/messageTypes";

export interface StorageQuotaDimension {
  percentage_used?: number;
  used_bytes: number;
  reserved_bytes: number;
  limit_bytes: number;
  remaining_bytes: number;
  over_quota?: boolean;
}

export interface LibraryUploadResult {
  attachment?: MessageAttachment;
}
