// Auto-link / Lexical evaluation (Phase 5 T10–T13):
// Misty retains its lightweight tokenizer + reference chips (`context_references.ts`)
// instead of adopting Lexical for macOS Core Beta to keep startup fast, bundle size
// small, and preserve the existing tested MIME/credential/undo safety guarantees.

export const MAX_CONTEXT_CHIPS = 8;
export const MAX_SHARED_ATTACHMENTS = 4;
export const MAX_DRAFT_CONTEXT_BYTES = 65_536;
export const MAX_SHARED_ATTACHMENT_BYTES = 16 * 1024 * 1024;

export type DraftContextKind =
  | "file"
  | "thread"
  | "model"
  | "project"
  | "pull-request"
  | "image-ocr";

export interface DraftContextRecord {
  kind: DraftContextKind;
  id: string;
  label: string;
  excerpt?: string;
}

const VALID_KINDS = new Set<string>([
  "file",
  "thread",
  "model",
  "project",
  "pull-request",
  "image-ocr",
]);

const SECRET_PREFIX_RE = /\b(?:sk-[A-Za-z0-9_-]{8,}|ghp_[A-Za-z0-9]{10,}|glpat-[A-Za-z0-9_-]{10,}|xox[baprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16})\b/;

function safeId(raw: string): boolean {
  const trimmed = raw.trim();
  return Boolean(trimmed) && !trimmed.includes("\0") && !trimmed.split(/[\\/]/).includes("..");
}

export function sanitizeDraftContext(
  records: readonly unknown[],
): DraftContextRecord[] {
  const out: DraftContextRecord[] = [];
  let totalBytes = 0;
  const encoder = new TextEncoder();

  for (const raw of records) {
    if (out.length >= MAX_CONTEXT_CHIPS) break;
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) continue;
    const item = raw as Partial<DraftContextRecord>;
    if (
      typeof item.kind !== "string" ||
      !VALID_KINDS.has(item.kind) ||
      typeof item.id !== "string" ||
      !safeId(item.id) ||
      typeof item.label !== "string" ||
      !item.label.trim()
    ) {
      continue;
    }
    const rawExcerpt =
      typeof item.excerpt === "string" && item.excerpt.trim() ? item.excerpt.trim() : undefined;
    const excerpt = rawExcerpt && !SECRET_PREFIX_RE.test(rawExcerpt) ? rawExcerpt : undefined;
    const clean: DraftContextRecord = {
      kind: item.kind as DraftContextKind,
      id: item.id.trim(),
      label: item.label.trim().slice(0, 120),
      ...(excerpt ? { excerpt: excerpt.slice(0, 4096) } : {}),
    };
    const size = encoder.encode(JSON.stringify(clean)).byteLength;
    if (totalBytes + size > MAX_DRAFT_CONTEXT_BYTES) break;
    totalBytes += size;
    out.push(clean);
  }

  return out;
}

export function validateSharedThreadAttachments(
  files: ReadonlyArray<{ name: string; size: number; mime?: string }>,
): { ok: true } | { ok: false; reason: string } {
  if (files.length > MAX_SHARED_ATTACHMENTS) {
    return {
      ok: false,
      reason: `Attach at most ${MAX_SHARED_ATTACHMENTS} files to a shared thread message.`,
    };
  }
  for (const file of files) {
    if (!file.name.trim() || file.name.includes("\0")) {
      return { ok: false, reason: "Attachment filename is invalid." };
    }
    if (!Number.isFinite(file.size) || file.size < 0 || file.size > MAX_SHARED_ATTACHMENT_BYTES) {
      return {
        ok: false,
        reason: `${file.name} exceeds the 16 MiB shared attachment limit.`,
      };
    }
  }
  return { ok: true };
}
