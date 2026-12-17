// Adapted from T3 Code guestAttachments.ts (3230a8a3, MIT © 2026 T3 Tools Inc.).
import type { GuestCommentFile } from "@misty/ui";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { decodeBody } from "./thread_body";
import type { OpenedMessage } from "./thread_types";

export const guestId = /^guest_[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/;
export const browserNonce = /^guest_[a-f0-9]{64}$/;

// Undefined means a comment without files. Null means fail closed on the
// entire attachment batch, including old or foreign message shapes.
export function guestCommentFiles(
  item: OpenedMessage,
): readonly GuestCommentFile[] | undefined | null {
  const { row, text } = item;
  const body = decodeBody<Record<string, unknown>>(row.body);
  if (!body || !("guest_files" in body)) return;
  const files = body.guest_files;
  if (
    row.kind !== "comment" ||
    item.failed ||
    row.edited_at ||
    !row.client_nonce ||
    !browserNonce.test(row.client_nonce) ||
    typeof body.guest_link_id !== "string" ||
    !guestId.test(body.guest_link_id) ||
    typeof body.guest_name !== "string" ||
    !text?.trim() ||
    body.text !== text ||
    Object.keys(body).length !== 4 ||
    !Array.isArray(files) ||
    !files.length ||
    files.length > 4
  )
    return null;
  const seen = new Set<string>();
  const encoder = new TextEncoder();
  let total = 0;
  const checked: GuestCommentFile[] = [];
  for (const entry of files) {
    const file = decodeBody<Record<string, unknown>>(entry);
    if (!file || Object.keys(file).length !== 2) return null;
    const { name, text } = file;
    if (
      typeof name !== "string" ||
      typeof text !== "string" ||
      name.length > 120 ||
      !/^[a-z0-9_][a-z0-9 ._()-]*\.(txt|md|csv|json)$/i.test(name) ||
      seen.has(name.toLowerCase()) ||
      name.includes("..") ||
      !text.trim() ||
      /[\p{Cf}\p{Cs}\uFFFD]/u.test(text) ||
      /\p{Cc}/u.test(text.replace(/[\r\n\t]/g, "")) ||
      containsReviewCredential(name + "\n" + text)
    )
      return null;
    total += encoder.encode(text).length;
    if (total > 16 * 1024) return null;
    seen.add(name.toLowerCase());
    checked.push(entry);
  }
  return checked;
}
