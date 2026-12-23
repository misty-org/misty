import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

export function messageReplyPreviewText(message: SpaceMessage): string {
  return message.content
    .map((span) => (span.type === "text" ? span.text : `@${span.label}`))
    .join("")
    .replace(/\s+/g, " ")
    .trim();
}

export function spansToText(content: SpaceMessage["content"]): string {
  return content.map((span) => (span.type === "text" ? span.text : `@${span.label}`)).join("");
}
