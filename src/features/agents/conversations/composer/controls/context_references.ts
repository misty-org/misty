// Adapted from T3 Code packages/shared/src/composerContextReferences.ts and
// composerContextClipboard.ts (3230a8a3, MIT © 2026 T3 Tools Inc.). The
// authoritative representation is always the user's visible, editable text.
import { linkedThreadFromLink } from "@/shared/lib/linked_thread_route";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { collectComposerModelMentions } from "./composer_model_mentions";

const CONTEXT_ID_PATTERN = /^[a-z0-9_-]{1,128}$/i;
const MAX_RECORDS = 200;
const MAX_FRAGMENT_CHARS = 64 * 1024;
export const CONTEXT_MIME = "application/x-misty-context-fragment+json";

function fnv1a64(value: string): string {
  let forward = 0x811c9dc5;
  let reverse = 0x9dc5811c;
  for (let index = 0; index < value.length; index += 1) {
    forward ^= value.charCodeAt(index);
    forward = Math.imul(forward, 0x01000193) >>> 0;
    reverse ^= value.charCodeAt(value.length - 1 - index);
    reverse = Math.imul(reverse, 0x01000193) >>> 0;
  }
  return `${forward.toString(16).padStart(8, "0")}${reverse.toString(16).padStart(8, "0")}`;
}

export function toComposerContextId(producerId: string): string {
  if (CONTEXT_ID_PATTERN.test(producerId)) return producerId;
  const slug = producerId
    .replace(/[^a-z0-9_-]+/gi, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48);
  return `${slug || "ctx"}-${fnv1a64(producerId)}`;
}

type ContextKind = "model" | "thread" | "project" | "pull" | "mention";
export interface ContextRecord {
  version: 1;
  kind: ContextKind;
  contextId: string;
  label: string;
  start: number;
  end: number;
}
const quoted =
  /(?:^|(?<=\s))(Thread|Project) “([\p{L}\p{M}\p{N} .,'’_+&-]{1,120})” \(([^\s()]{1,1024})\)/gu;
const linkedPull =
  /(?<![^\s(<])https:\/\/(github\.com|gitlab\.com)\/([a-zA-Z0-9._/-]{1,400}?)(\/pull\/|\/-\/merge_requests\/)([1-9]\d{0,14})(?=$|[\s)>])/gu;
const file =
  /(?<!\S)@(?:"([^"\r\n]{1,512})"|([\p{L}\p{M}\p{N}_.-]+(?:\/[\p{L}\p{M}\p{N}_.-]+)+))(?=\s|$)/gu;
export function composerContextRecords(text: string) {
  const records: ContextRecord[] = [];
  if (text.length > MAX_FRAGMENT_CHARS) return records;
  const add = (kind: ContextKind, start: number, source: string, label: string) => {
    if (records.length >= MAX_RECORDS || containsReviewCredential(source)) return;
    records.push({
      version: 1,
      kind,
      contextId: toComposerContextId(kind + "_" + source),
      label,
      start,
      end: start + source.length,
    });
  };
  for (const occurrence of collectComposerModelMentions(text)) {
    if (
      !/^[a-z0-9][a-z0-9._:/@+[\]~-]{0,199}$/i.test(occurrence.model) ||
      occurrence.model.includes("://")
    )
      continue;
    add(
      "model",
      occurrence.start,
      occurrence.source,
      occurrence.instanceId + "/" + occurrence.model,
    );
  }
  for (const match of text.matchAll(quoted)) {
    if (match[1] === "Thread" && linkedThreadFromLink(match[3]))
      add("thread", match.index, match[0], match[2]);
    else if (match[1] === "Project" && /^[A-Za-z0-9_-]{1,64}$/.test(match[3]))
      add("project", match.index, match[0], match[2]);
  }
  for (const match of text.matchAll(linkedPull)) {
    if (
      (match[1] === "github.com") !== (match[3] === "/pull/") ||
      match[2].split("/").some((part) => !part || /^\.+$/.test(part))
    )
      continue;
    add(
      "pull",
      match.index,
      match[0],
      match[2] + (match[1] === "github.com" ? "#" : "!") + match[4],
    );
  }
  for (const match of text.matchAll(file)) {
    const path = match[1] || match[2];
    if (
      path.includes(":") ||
      path.includes("\\") ||
      path.startsWith("~") ||
      path.split("/").some((part) => !part || part === "..")
    )
      continue;
    add("mention", match.index, match[0], path);
  }
  return records
    .sort((a, b) => a.start - b.start)
    .filter((item, index, all) => index === 0 || item.start >= all[index - 1].end);
}

// Scope is a short-lived random composer ID. No account, profile, session,
// file, provider configuration or tool payload travels in the clipboard.
export function encodeContextFragment(text: string, scope: string) {
  if (!scope || !text || text.length > MAX_FRAGMENT_CHARS || containsReviewCredential(text))
    return null;
  const records = composerContextRecords(text);
  if (!records.length) return null;
  const raw = JSON.stringify({ version: 1, source: { scope }, records });
  return raw.length <= MAX_FRAGMENT_CHARS ? raw : null;
}
export function matchesContextFragment(raw: string, text: string, scope: string) {
  if (!raw || raw.length > MAX_FRAGMENT_CHARS) return false;
  // Rebuild rather than trust clipboard-supplied IDs, ranges or labels.
  return raw === encodeContextFragment(text, scope);
}

export function withoutReference(text: string, record: ContextRecord) {
  const pad =
    text[record.end] === " " && (record.start === 0 || text[record.start - 1] === " ") ? 1 : 0;
  return text.slice(0, record.start) + text.slice(record.end + pad);
}
