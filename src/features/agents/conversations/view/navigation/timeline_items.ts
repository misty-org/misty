// Adapted from T3 Code apps/web/src/components/chat/timelineMinimapItems.ts
// at 3230a8a3. MIT © 2026 T3 Tools Inc. See NOTICE.
import type { TimelineMinimapItem } from "@misty/ui";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { visibleConversationContent } from "@/features/agents/conversations/view/conversation_turns";
import { splitReplyQuote } from "@/features/agents/conversations/view/reply_quote";
import { splitsSurrogatePair } from "@/features/agents/conversations/view/citations/citation_text";

// The preview is a small, plain-text excerpt. Never pass the context envelope,
// ledger, tools, errors, or a quoted previous prompt to the index.
function excerpt(text: string) {
  const preview = text.replace(/\s+/g, " ").trim();
  const end = splitsSurrogatePair(preview, 280) ? 279 : 280;
  return preview.slice(0, end);
}

export function timelineItems(messages: readonly GlobalAiMessage[]): TimelineMinimapItem[] {
  const items: TimelineMinimapItem[] = [];
  let current: TimelineMinimapItem | undefined;
  for (const message of messages) {
    if (message.role === "user") {
      const { body } = splitReplyQuote(visibleConversationContent(message.content, "user"));
      current = {
        id: message.id,
        prompt: excerpt(body) || (message.attachments?.length ? "Attachment" : "Prompt"),
      };
      items.push(current);
    } else if (current && message.role === "assistant" && message.state === "completed") {
      const text = excerpt(visibleConversationContent(message.content, "assistant"));
      if (text) current.answer = text;
    }
  }
  return items;
}
