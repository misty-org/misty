import type { LocalToolHandler } from "@/features/agents/tools/host";
import { readRoute, segment, spacePath } from "./api";
import { integer, text } from "./args";
import type { Member } from "./members";
import { routedTool } from "./routing";

interface MessageSpan {
  type: string;
  text?: string;
  user_id?: string;
  label?: string;
}

interface SpaceMessage {
  id: string;
}

const search = routedTool("read", async (request, space) => {
  const query = text(request.input, "query").trim();
  const limit = integer(request.input, "limit");
  const count = limit === undefined || limit < 1 || limit > 50 ? 20 : limit;
  const path = query
    ? spacePath(space.id, `/messages/search?q=${segment(query)}&limit=${count}`)
    : spacePath(space.id, "/messages?limit=100");
  const { messages } = await readRoute<{ messages: SpaceMessage[] }>(request, path);
  const matches = messages.slice(0, count);
  return { messages: matches, count: matches.length };
});

export function messageSpans(message: string, recipient?: Member): MessageSpan[] {
  const plain = [{ type: "text", text: message }];
  if (!recipient?.name.trim()) return plain;
  const needle = `@${recipient.name}`.toLowerCase();
  const lower = message.toLowerCase();
  const spans: MessageSpan[] = [];
  let from = 0;
  let emitted = 0;
  for (;;) {
    const index = lower.indexOf(needle, from);
    if (index < 0) break;
    const end = index + needle.length;
    if (end < message.length && /[A-Za-z0-9_]/.test(message[end])) {
      from = end;
      continue;
    }
    if (index > emitted) spans.push({ type: "text", text: message.slice(emitted, index) });
    spans.push({ type: "mention", user_id: recipient.user_id, label: recipient.name });
    from = end;
    emitted = end;
  }
  if (emitted === 0) return plain;
  if (emitted < message.length) spans.push({ type: "text", text: message.slice(emitted) });
  return spans;
}

/** Agents may search Space messages, never post directly to a Space without owner approval. */
export const messageTools: Record<string, LocalToolHandler> = {
  "message.search": search,
};
