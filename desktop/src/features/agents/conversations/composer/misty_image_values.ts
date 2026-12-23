import { checkAttachment, largestAttachment } from "@misty/work/host/queued_messages";

const accepted = new Set([
  "image/jpeg",
  "image/png",
  "image/webp",
  "application/pdf",
  "text/plain",
  "text/markdown",
  "text/csv",
  "application/json",
  "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
]);
export const maxMistyDraftAttachments = 4;
export const maxMistyImageBytes = largestAttachment;
export const maxMistyTextBytes = 1024 * 1024;
export function validateMistyImage(file: File) {
  if (!accepted.has(file.type))
    throw new Error(`${file.name} must be an image, PDF, Word document, or text file.`);
  checkAttachment(file);
}
