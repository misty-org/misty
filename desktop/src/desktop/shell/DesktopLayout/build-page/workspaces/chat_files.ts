import { readWebFile } from "@/api/client/web_file";
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { useCallback, useMemo } from "react";
import { create } from "zustand";
import { toHex } from "@misty/work/hashes/sha256";
import {
  checkAttachment,
  uploadAttachment,
  type QueuedAttachment,
} from "@misty/work/host/queued_messages";
import { apiRequest } from "@/api/client/request";
import {
  attachmentDataUrl,
  isPastedText,
  mostDraftAttachments,
  pastedText,
  type EngineRunFile,
  type MistyImageAttachment,
} from "@/features/agents/composer_controls";
import { formatBytes } from "@/shared/lib/format";
import { hasTauriInternals, safeTauriAssetUrl } from "@/shared/platform/tauri";
import { makeSessionItemId } from "./workspace_structured_session_store";

/** A file that waits in a message box, with its content or saved desktop media path. */
export interface ChatFile extends MistyImageAttachment {
  /** Path saved on disk via `chat_media_save` for large files, avoiding base64 memory inflation. */
  savedPath?: string;
}

/**
 * Files up to 8 MiB encode quickly inline as data URLs (for image vision inputs and compact remote
 * transfers). Larger files (up to 64 MiB: video, audio, archives, binaries, large PDFs) stream raw
 * bytes straight to `chat_media_save` on desktop without base64 inflation in JS memory.
 */
const INLINE_DATA_URL_LIMIT = 8 * 1024 * 1024;
const MAX_KEPT_RAW_FILES = 64;

const EXTENSION_MIME: Record<string, string> = {
  apng: "image/apng",
  avi: "video/x-msvideo",
  avif: "image/avif",
  bmp: "image/bmp",
  bz2: "application/x-bzip2",
  c: "text/plain",
  cc: "text/plain",
  cpp: "text/plain",
  css: "text/css",
  csv: "text/csv",
  doc: "application/msword",
  docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  flac: "audio/flac",
  gif: "image/gif",
  go: "text/plain",
  gz: "application/gzip",
  h: "text/plain",
  heic: "image/heic",
  htm: "text/html",
  html: "text/html",
  java: "text/plain",
  jpeg: "image/jpeg",
  jpg: "image/jpeg",
  js: "text/javascript",
  json: "application/json",
  jsx: "text/javascript",
  kt: "text/plain",
  log: "text/plain",
  m4a: "audio/mp4",
  m4v: "video/x-m4v",
  md: "text/markdown",
  mkv: "video/x-matroska",
  mov: "video/quicktime",
  mp3: "audio/mpeg",
  mp4: "video/mp4",
  ogg: "audio/ogg",
  opus: "audio/opus",
  pdf: "application/pdf",
  png: "image/png",
  ppt: "application/vnd.ms-powerpoint",
  pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
  py: "text/plain",
  rar: "application/vnd.rar",
  rb: "text/plain",
  rs: "text/plain",
  rtf: "application/rtf",
  sh: "text/plain",
  sql: "text/plain",
  svg: "image/svg+xml",
  swift: "text/plain",
  tar: "application/x-tar",
  tgz: "application/gzip",
  toml: "text/plain",
  ts: "text/plain",
  tsv: "text/tab-separated-values",
  tsx: "text/plain",
  txt: "text/plain",
  wav: "audio/wav",
  webm: "video/webm",
  webp: "image/webp",
  xls: "application/vnd.ms-excel",
  xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  xml: "application/xml",
  yaml: "text/yaml",
  yml: "text/yaml",
  zip: "application/zip",
  "7z": "application/x-7z-compressed",
};

function inferMimeType(name: string, declared: string): string {
  const clean = declared.trim().toLowerCase();
  if (clean && clean !== "application/octet-stream") return clean;
  const dot = name.lastIndexOf(".");
  if (dot > 0) {
    const guessed = EXTENSION_MIME[name.slice(dot + 1).toLowerCase()];
    if (guessed) return guessed;
  }
  return clean || "application/octet-stream";
}

function errorText(cause: unknown, fallback: string): string {
  if (typeof cause === "string" && cause.trim()) return cause;
  if (cause instanceof Error && cause.message.trim()) return cause.message;
  return fallback;
}

function mediaConversationId(where: readonly string[]): string {
  for (let index = where.length - 1; index >= 0; index -= 1) {
    const raw = (where[index] ?? "").trim();
    if (!raw || raw === "new") continue;
    const safe = raw.replace(/[^A-Za-z0-9_-]/g, "_").slice(0, 128);
    if (safe) return safe;
  }
  return "draft";
}

// Files stay in this window's memory until they are sent. They never enter device storage.
const useChatFilesStore = create<Record<string, ChatFile[]>>(() => ({}));
const rawFiles = new Map<string, File>();
const objectUrls = new Map<string, string>();

const NONE: ChatFile[] = [];

function rememberRawFile(id: string, file: File) {
  rawFiles.delete(id);
  rawFiles.set(id, file);
  while (rawFiles.size > MAX_KEPT_RAW_FILES) {
    const oldest = rawFiles.keys().next().value;
    if (!oldest) break;
    forgetFileResources(oldest);
  }
}

function createObjectPreview(id: string, file: File): string {
  if (typeof URL === "undefined" || typeof URL.createObjectURL !== "function") return "";
  const url = URL.createObjectURL(file);
  objectUrls.set(id, url);
  return url;
}

function forgetFileResources(id: string) {
  rawFiles.delete(id);
  const url = objectUrls.get(id);
  if (url) {
    objectUrls.delete(id);
    if (typeof URL !== "undefined" && typeof URL.revokeObjectURL === "function") {
      URL.revokeObjectURL(url);
    }
  }
}

function change(key: string, next: (files: ChatFile[]) => ChatFile[]) {
  useChatFilesStore.setState((all) => {
    const files = next(all[key] ?? NONE);
    if (files.length) return { ...all, [key]: files };
    const { [key]: _none, ...rest } = all;
    return rest;
  }, true);
}

function updateOne(key: string, id: string, patch: Partial<ChatFile>) {
  change(key, (files) => files.map((file) => (file.id === id ? { ...file, ...patch } : file)));
}

async function saveMediaRaw(conversation: string, file: File): Promise<string> {
  const bytes = await file.arrayBuffer();
  return tauriInvoke<string>("chat_media_save", bytes, {
    headers: {
      "x-conversation": encodeURIComponent(conversation),
      "x-file-name": encodeURIComponent(file.name),
    },
  });
}

async function prepareInline(file: File): Promise<ChatFile> {
  const name = file.name;
  const mimeType = inferMimeType(name, file.type);
  const byteSize = file.size;
  checkAttachment({ name, size: byteSize });
  const previewUrl = attachmentDataUrl(await file.arrayBuffer(), mimeType);
  const id = makeSessionItemId("file");
  rememberRawFile(id, file);
  return { id, name, mimeType, byteSize, width: 0, height: 0, previewUrl, state: "ready" };
}

function stageLarge(key: string, conversation: string, file: File): ChatFile {
  const name = file.name;
  const mimeType = inferMimeType(name, file.type);
  const byteSize = file.size;
  checkAttachment({ name, size: byteSize });
  const id = makeSessionItemId("file");
  rememberRawFile(id, file);
  const previewUrl = mimeType.startsWith("image/") ? createObjectPreview(id, file) : "";
  const desktop = hasTauriInternals();
  const staged: ChatFile = {
    id,
    name,
    mimeType,
    byteSize,
    width: 0,
    height: 0,
    previewUrl,
    state: desktop ? "preparing" : "ready",
  };
  if (desktop) {
    void saveMediaRaw(conversation, file).then(
      (savedPath) => updateOne(key, id, { state: "ready", savedPath, error: undefined }),
      (cause: unknown) =>
        updateOne(key, id, {
          state: "failed",
          error: errorText(cause, `Misty couldn't save ${name}.`),
        }),
    );
  }
  return staged;
}

/** The files that go with a message. A long paste isn't one: `wordsFor` puts it in the words. */
export const filesToSend = (files: readonly ChatFile[]): EngineRunFile[] =>
  files
    .filter((file) => file.previewUrl.startsWith("data:") && !isPastedText(file))
    .map(({ name, mimeType, previewUrl }) => ({ name, mimeType, dataUrl: previewUrl }));

function hasSavedPath(file: unknown): file is ChatFile & { savedPath: string } {
  return (
    typeof file === "object" &&
    file !== null &&
    "savedPath" in file &&
    typeof (file as { savedPath?: unknown }).savedPath === "string" &&
    (file as { savedPath: string }).savedPath.length > 0
  );
}

/**
 * What a message says: its words, then every long paste in full, plus references for large files saved
 * to disk. Where a message can't be that long, `pastes: "file"` leaves a paste an attached file.
 */
export function wordsFor(
  text: string,
  files: readonly unknown[],
  pastes: "text" | "file" = "text",
  options?: { elsewhere?: boolean },
): string {
  const inline = pastes === "text" ? files.filter(isPastedText) : [];
  const others = files.length - inline.length;
  const written =
    text.trim() || (others ? `Look at the attached ${others === 1 ? "file" : "files"}.` : "");
  const base = [written, ...inline.map(pastedText)].filter(Boolean).join("\n\n");
  if (!base || written.startsWith("/")) return base;
  if (options?.elsewhere) return base;
  const saved = files.filter(hasSavedPath);
  if (!saved.length) return base;
  const lines = saved.map(
    (file) =>
      `- ${file.savedPath} (${formatBytes(file.byteSize)}, ${file.mimeType || "application/octet-stream"})`,
  );
  return `${base}\n\n(I attached ${saved.length === 1 ? "a large file" : "large files"} saved in this chat's media folder. Read or inspect ${saved.length === 1 ? "it" : "them"} with your file tools:)\n${lines.join("\n")}`;
}

/** The files in one chat's message box. */
export function useChatFiles(...where: string[]) {
  const key = JSON.stringify(where);
  const conversation = mediaConversationId(where);
  const attachments = useChatFilesStore((all) => all[key] ?? NONE);
  const onAddFiles = useCallback(
    async (files: File[]) => {
      const current = useChatFilesStore.getState()[key] ?? NONE;
      const room = Math.max(0, mostDraftAttachments - current.length);
      const batch = files.slice(0, room);
      if (!batch.length) return;
      const added = await Promise.all(
        batch.map((file) =>
          file.size > INLINE_DATA_URL_LIMIT
            ? Promise.resolve(stageLarge(key, conversation, file))
            : prepareInline(file),
        ),
      );
      change(key, (before) => [...before, ...added].slice(0, mostDraftAttachments));
    },
    [conversation, key],
  );
  const onRetryAttachment = useCallback(
    async (attachment: ChatFile) => {
      const raw = rawFiles.get(attachment.id);
      if (!raw || !hasTauriInternals()) return;
      updateOne(key, attachment.id, { state: "preparing", error: undefined });
      try {
        const savedPath = await saveMediaRaw(conversation, raw);
        updateOne(key, attachment.id, { state: "ready", savedPath, error: undefined });
      } catch (cause) {
        updateOne(key, attachment.id, {
          state: "failed",
          error: errorText(cause, `Misty couldn't save ${attachment.name}.`),
        });
      }
    },
    [conversation, key],
  );
  const onRemoveAttachment = useCallback(
    ({ id }: ChatFile) => {
      forgetFileResources(id);
      change(key, (files) => files.filter((file) => file.id !== id));
    },
    [key],
  );
  /** Empties the box, or puts files back that couldn't be sent. */
  const setFiles = useCallback((files: ChatFile[]) => change(key, () => files), [key]);
  const composer = useMemo(
    () => ({
      attachments,
      maxAttachments: mostDraftAttachments,
      onAddFiles,
      onRetryAttachment,
      onRemoveAttachment,
    }),
    [attachments, onAddFiles, onRemoveAttachment, onRetryAttachment],
  );
  return { files: attachments, setFiles, composer };
}

function bytesFromDataUrl(dataUrl: string): Uint8Array<ArrayBuffer> {
  // The page's own network rules don't let it fetch a data: address.
  const content = atob(dataUrl.slice(dataUrl.indexOf(",") + 1));
  const buffer = new ArrayBuffer(content.length);
  const bytes = new Uint8Array(buffer);
  for (let index = 0; index < content.length; index += 1) bytes[index] = content.charCodeAt(index);
  return bytes;
}

/** Resolves a staged ChatFile into a Blob for Space attachment upload. */
export async function chatFileToBlob(file: ChatFile): Promise<Blob> {
  const raw = rawFiles.get(file.id);
  if (raw) return raw;
  if (file.previewUrl.startsWith("data:")) {
    const bytes = bytesFromDataUrl(file.previewUrl);
    return new Blob([bytes], { type: inferMimeType(file.name, file.mimeType) });
  }
  if (file.savedPath && hasTauriInternals()) {
    const blob = await readWebFile(safeTauriAssetUrl(file.savedPath)).catch(() => {
      throw new Error(`Misty could not read ${file.name}.`);
    });
    return new Blob([blob], { type: inferMimeType(file.name, blob.type || file.mimeType) });
  }
  throw new Error(`Misty could not read ${file.name}.`);
}

/** Sends files ahead of the message they go with, for a computer that reads them from the server. */
export const uploadFiles = (files: readonly ChatFile[]): Promise<QueuedAttachment[]> =>
  Promise.all(
    files.map(async ({ id, name, mimeType, previewUrl }) => {
      const raw = rawFiles.get(id);
      const bytes: Uint8Array<ArrayBuffer> = raw
        ? new Uint8Array(await raw.arrayBuffer())
        : bytesFromDataUrl(previewUrl);
      const sha256 = toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)));
      return uploadAttachment(apiRequest, {
        name,
        mime: inferMimeType(name, mimeType),
        sha256,
        bytes,
      });
    }),
  );
