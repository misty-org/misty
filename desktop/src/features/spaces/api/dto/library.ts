import type { MessageAttachment } from "@misty/work/spaces/message_types";
export type * from "@misty/work/spaces/member_types";
export type * from "@misty/work/spaces/conversation_types";

export type { MessageAttachment } from "@misty/work/spaces/message_types";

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
