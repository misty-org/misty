import * as uploads from "./libraryUpload";
import type { LibraryUploadOptions } from "./libraryUpload";
import type { MessageAttachment } from "@misty/work/spaces/messageTypes";
import { attachmentDownloadPath, attachmentPath } from "@misty/work/spaces/attachmentPaths";
import { spaceRequest } from "./api";
import { downloadProtectedFile, fetchProtectedBlob } from "./protectedDownload";

export interface AttachmentPatch {
  display_name?: string;
  alt_text?: string;
  spoiler?: boolean;
  duration_ms?: number;
  waveform?: number[];
  transcript?: string;
}

export const spaceAttachmentsAPI = {
  uploadLibraryPath: (
    spaceId: string,
    path: string,
    purpose: "attachment",
    options?: LibraryUploadOptions,
  ) => uploads.uploadLibraryPath(spaceId, path, purpose, options),
  uploadLibraryBlob: (
    spaceId: string,
    blob: Blob,
    filename: string,
    purpose: "attachment",
    options?: LibraryUploadOptions,
  ) => uploads.uploadLibraryBlob(spaceId, blob, filename, purpose, options),
  discardUnsentAttachment: (spaceId: string, uploadId: string) =>
    uploads.discardUnsentAttachment(spaceId, uploadId),
  attachmentContent: (spaceId: string, attachmentId: string) =>
    fetchProtectedBlob(attachmentDownloadPath(spaceId, attachmentId)),
  downloadAttachment: (spaceId: string, attachmentId: string, filename: string) =>
    downloadProtectedFile(attachmentDownloadPath(spaceId, attachmentId), filename),
  updateAttachment: async (
    spaceId: string,
    attachmentId: string,
    patch: AttachmentPatch,
  ): Promise<MessageAttachment> => {
    const response = await spaceRequest<{ attachment: MessageAttachment }>(
      attachmentPath(spaceId, attachmentId),
      {
        method: "PATCH",
        body: JSON.stringify(patch),
      },
    );
    return response.attachment;
  },
};
