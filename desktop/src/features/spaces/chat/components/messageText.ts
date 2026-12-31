import { messagePlainPreview } from "@misty/work/spaces/messageFormat";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

export function messageReplyPreviewText(message: SpaceMessage): string {
  return messagePlainPreview(message.content, { hideSpoilers: true });
}

export function spansToText(content: readonly SpaceMessage["content"][number][]): string {
  return content.map((span) => (span.type === "text" ? span.text : `@${span.label}`)).join("");
}
