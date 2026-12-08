import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

const handoffMark = "Handoff:";
const claimMark = "Working on:";

type PostMessage = Pick<SpaceMessage, "sender_kind" | "content" | "origin">;

export type SpacePost = { kind: "handoff" | "claim"; text: string };

export function handoffBody(text: string): string {
  return `${handoffMark}\n${text.trim()}`;
}

export function plainText(content: SpaceMessage["content"]): string {
  return content
    .map((span) =>
      span.type === "text" ? span.text : span.type === "mention" ? `@${span.label}` : span.label,
    )
    .join("");
}

function afterMark(text: string, mark: string): string | undefined {
  const trimmed = text.trimStart();
  if (trimmed.slice(0, mark.length).toLowerCase() !== mark.toLowerCase()) return undefined;
  return trimmed.slice(mark.length).trim() || undefined;
}

export function readSpacePost(message: PostMessage): SpacePost | undefined {
  if (message.sender_kind !== "person" || message.origin?.kind) return undefined;
  const text = plainText(message.content);
  const handoff = afterMark(text, handoffMark);
  if (handoff) return { kind: "handoff", text: handoff };
  const claim = afterMark(text, claimMark);
  return claim ? { kind: "claim", text: claim.replace(/\s+/g, " ") } : undefined;
}

export interface IncomingHandoff {
  id: string;
  agentId?: string;
  conversationId: string;
  fromUserId: string;
  fromName: string;
  text: string;
  createdAt: string;
}

const mentions = (span: SpaceMessage["content"][number], me: string) =>
  span.type === "mention" && "user_id" in span && span.user_id === me;

export function handoffIsFor(message: SpaceMessage, me: string): boolean {
  if (!me || message.sender_user_id === me || message.local_delivery_state) return false;
  if (readSpacePost(message)?.kind !== "handoff") return false;
  return message.content.some((span) => mentions(span, me));
}

export function incomingHandoffs(
  messages: readonly SpaceMessage[],
  me: string,
): IncomingHandoff[] {
  return messages
    .filter((message) => handoffIsFor(message, me))
    .map((received) => {
      const message = {
        ...received,
        content: received.content.filter((span) => !mentions(span, me)),
      };
      const agent = message.content.find(
        (span): span is Extract<typeof span, { agent_id: string }> =>
          span.type === "mention" && "agent_id" in span,
      );
      const words = agent
        ? readSpacePost({ ...message, content: message.content.filter((span) => span !== agent) })
        : undefined;
      return {
        id: message.id,
        ...(agent ? { agentId: agent.agent_id } : {}),
        conversationId: message.conversation_id ?? "",
        fromUserId: message.sender_user_id,
        fromName: message.sender_name,
        text: (words ?? readSpacePost(message)!).text,
        createdAt: message.created_at,
      };
    });
}

export function pendingHandoffs(
  handoffs: readonly IncomingHandoff[],
  handled: readonly string[],
): IncomingHandoff[] {
  const done = new Set(handled);
  const seen = new Set<string>();
  return handoffs
    .filter((handoff) => {
      if (done.has(handoff.id) || seen.has(handoff.id)) return false;
      seen.add(handoff.id);
      return true;
    })
    .sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}
