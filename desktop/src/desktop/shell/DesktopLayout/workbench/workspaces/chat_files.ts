import { useCallback, useMemo } from "react";
import { create } from "zustand";
import { toHex } from "@misty/work/hashes/sha256";
import { uploadAttachment, type QueuedAttachment } from "@misty/work/host/queued_messages";
import { apiRequest } from "@/api/client/request";
import {
  attachmentDataUrl,
  mostDraftAttachments,
  type EngineRunFile,
  type MistyImageAttachment,
} from "@/features/agents/composer_controls";
import { makeSessionItemId } from "./workspace_structured_session_store";

/** A file that waits in a message box, with its content. */
export type ChatFile = MistyImageAttachment;

// Files stay in this window's memory until they are sent. They never enter device storage.
const useChatFilesStore = create<Record<string, ChatFile[]>>(() => ({}));

const NONE: ChatFile[] = [];

function change(key: string, next: (files: ChatFile[]) => ChatFile[]) {
  useChatFilesStore.setState((all) => {
    const files = next(all[key] ?? NONE);
    if (files.length) return { ...all, [key]: files };
    const { [key]: _none, ...rest } = all;
    return rest;
  }, true);
}

async function read(file: File): Promise<ChatFile> {
  const { name, type: mimeType, size: byteSize } = file;
  const previewUrl = attachmentDataUrl(await file.arrayBuffer(), mimeType);
  const id = makeSessionItemId("file");
  return { id, name, mimeType, byteSize, width: 0, height: 0, previewUrl, state: "ready" };
}

export const filesToSend = (files: readonly ChatFile[]): EngineRunFile[] =>
  files.map(({ name, mimeType, previewUrl }) => ({ name, mimeType, dataUrl: previewUrl }));

/** What a message says when it has only files. */
export const wordsFor = (text: string, files: readonly unknown[]) =>
  text.trim() ||
  (files.length ? `Look at the attached ${files.length === 1 ? "file" : "files"}.` : "");

/** The files in one chat's message box. */
export function useChatFiles(...where: string[]) {
  const key = JSON.stringify(where);
  const attachments = useChatFilesStore((all) => all[key] ?? NONE);
  const onAddFiles = useCallback(
    async (files: File[]) => {
      const added = await Promise.all(files.map(read));
      change(key, (before) => [...before, ...added].slice(0, mostDraftAttachments));
    },
    [key],
  );
  const onRemoveAttachment = useCallback(
    ({ id }: ChatFile) => change(key, (files) => files.filter((file) => file.id !== id)),
    [key],
  );
  /** Empties the box, or puts files back that couldn't be sent. */
  const setFiles = useCallback((files: ChatFile[]) => change(key, () => files), [key]);
  const composer = useMemo(
    () => ({ attachments, maxAttachments: mostDraftAttachments, onAddFiles, onRemoveAttachment }),
    [attachments, onAddFiles, onRemoveAttachment],
  );
  return { files: attachments, setFiles, composer };
}

/** Sends files ahead of the message they go with, for a computer that reads them from the server. */
export const uploadFiles = (files: readonly ChatFile[]): Promise<QueuedAttachment[]> =>
  Promise.all(
    files.map(async ({ name, mimeType, previewUrl }) => {
      // The page's own network rules don't let it fetch a data: address.
      const content = atob(previewUrl.slice(previewUrl.indexOf(",") + 1));
      const bytes = Uint8Array.from(content, (letter) => letter.charCodeAt(0));
      const sha256 = toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)));
      return uploadAttachment(apiRequest, { name, mime: mimeType, sha256, bytes });
    }),
  );
