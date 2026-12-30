import { errorStatus, type ServerRequest } from "./conversations_api";

export type DraftTargetKind = "thread" | "workspace" | "bot" | "shared" | "page" | "other";

export interface SyncedDraft {
  draft_key: string;
  target_kind: DraftTargetKind;
  target_id: string;
  title: string;
  folder_label: string;
  body: string;
  updated_at: string;
  device_id: string;
}

export interface SaveDraftInput {
  draft_key: string;
  target_kind: DraftTargetKind;
  target_id?: string;
  title?: string;
  folder_label?: string;
  body: string;
  updated_at?: string;
  device_id?: string;
}

export const draftsTopic = "drafts";
export const MAX_SYNCED_DRAFT_BODY_BYTES = 65_536;

const draftsPath = "/me/drafts";

const VALID_TARGET_KINDS = new Set<string>([
  "thread",
  "workspace",
  "bot",
  "shared",
  "page",
  "other",
]);

export function normalizeDraftTargetKind(value: unknown): DraftTargetKind {
  return typeof value === "string" && VALID_TARGET_KINDS.has(value)
    ? (value as DraftTargetKind)
    : "other";
}

const SECRET_PATTERNS: readonly RegExp[] = [
  /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)/g,
  /\bsk-[A-Za-z0-9_-]+/gi,
  /\b(?:gh[pousr]_|github_pat_|glpat-|xox[abprs]-)[A-Za-z0-9_-]{10,}/g,
  /\bAKIA[0-9A-Z]{16}\b/g,
  /\bbearer\s+\S+/gi,
  /\b(?:api[_-]?key|access[_-]?token|refresh[_-]?token|client[_-]?secret|auth[_-]?token|token|password|passwd|secret)\s*[=:]\s*\S+/gi,
];

/**
 * Masks obvious credentials, API keys, and tokens before syncing a draft to the server.
 * Callers keep the unredacted text intact on local disk.
 */
export function redactDraftSecrets(text: string): string {
  let out = text.replace(/\0/g, "");
  for (const pattern of SECRET_PATTERNS) {
    out = out.replace(pattern, "***");
  }
  return out;
}

/**
 * Truncates a string to at most `maxBytes` UTF-8 bytes without splitting surrogate pairs.
 */
export function clampUtf8Bytes(text: string, maxBytes: number): string {
  const encoder = new TextEncoder();
  if (encoder.encode(text).byteLength <= maxBytes) return text;
  let lo = 0;
  let hi = text.length;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    const slice = text.slice(0, mid);
    if (encoder.encode(slice).byteLength <= maxBytes) lo = mid;
    else hi = mid - 1;
  }
  // Avoid cutting right between a high and low surrogate.
  if (lo > 0) {
    const code = text.charCodeAt(lo - 1);
    if (code >= 0xd800 && code <= 0xdbff) lo -= 1;
  }
  return text.slice(0, lo);
}

/** Lists all unsent drafts stored on the server for the signed-in owner. */
export async function listDrafts(request: ServerRequest): Promise<SyncedDraft[]> {
  const response = await request<{ drafts?: SyncedDraft[] }>(draftsPath);
  return Array.isArray(response?.drafts) ? response.drafts : [];
}

/** Upserts a single unsent draft on the server after redacting obvious credentials. */
export async function saveDraft(
  request: ServerRequest,
  input: SaveDraftInput,
): Promise<SyncedDraft> {
  const safeBody = clampUtf8Bytes(redactDraftSecrets(input.body), MAX_SYNCED_DRAFT_BODY_BYTES);
  return request<SyncedDraft>(draftsPath, {
    method: "PUT",
    body: JSON.stringify({
      draft_key: input.draft_key,
      target_kind: normalizeDraftTargetKind(input.target_kind),
      target_id: input.target_id ?? "",
      title: input.title ?? "",
      folder_label: input.folder_label ?? "",
      body: safeBody,
      ...(input.updated_at ? { updated_at: input.updated_at } : {}),
      ...(input.device_id ? { device_id: input.device_id } : {}),
    }),
  });
}

/** Deletes a single unsent draft on the server. Missing drafts succeed idempotently. */
export async function deleteDraft(request: ServerRequest, draftKey: string): Promise<void> {
  await request(`${draftsPath}?key=${encodeURIComponent(draftKey)}`, {
    method: "DELETE",
  }).catch((error) => {
    if (errorStatus(error) !== 404) throw error;
  });
}
