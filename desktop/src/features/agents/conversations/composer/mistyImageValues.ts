import { largestAttachment } from "@misty/work/host/queuedMessages";

export const maxMistyDraftAttachments = 4;
export const maxMistyImageBytes = largestAttachment;
export const maxMistyTextBytes = 1024 * 1024;
