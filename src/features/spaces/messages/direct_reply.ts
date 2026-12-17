import type { ChatPost } from "./social_api";

export interface DirectReply {
  author: string;
  excerpt: string;
}

// Personal conversations use plain text. Send exactly the preview shown in
// the composer, without copying file data or assuming native thread support.
export function directReply(author: string, post: ChatPost): DirectReply {
  const clean = (value: string) => value.replace(/\s+/g, " ").trim();
  const text = clean(post.body) || clean(post.attachments?.[0]?.name ?? "Attachment");
  const points = Array.from(text);
  return {
    author: clean(author),
    excerpt: points.length > 180 ? points.slice(0, 179).join("") + "…" : text,
  };
}

export function directBody(text: string, reply?: DirectReply) {
  if (!reply) return text.trim();
  return [`> ${reply.author} — ${reply.excerpt}`, text.trim()].filter(Boolean).join("\n\n");
}

export function directError(body: string) {
  if (body.includes("\0")) return "Remove the null character before sending.";
  if (body.length <= 8000) return;
  const extra = Array.from(body).length - 8000;
  if (extra > 0)
    return `Shorten your message by ${extra.toLocaleString()} ${extra === 1 ? "character" : "characters"}.`;
}

const groupWindow = 7 * 60 * 1000;
export function canGroupPost(post: ChatPost, previous?: ChatPost) {
  if (
    post.body.startsWith("> ") ||
    !previous ||
    previous.sender_user_id !== post.sender_user_id ||
    post.seq !== previous.seq + 1
  )
    return false;
  const before = new Date(previous.created_at);
  const next = new Date(post.created_at);
  const gap = next.getTime() - before.getTime();
  return gap >= 0 && gap <= groupWindow && next.toDateString() === before.toDateString();
}
