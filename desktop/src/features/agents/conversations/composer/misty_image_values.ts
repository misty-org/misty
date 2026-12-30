import { largestAttachment } from "@misty/work/host/queued_messages";

export const maxMistyDraftAttachments = 4;
export const maxMistyImageBytes = largestAttachment;
export const maxMistyTextBytes = 1024 * 1024;
