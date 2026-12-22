import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MessageToolRows,
  MessageTools,
  notify,
  type MessageTool,
} from "@misty/ui";
import { Copy, Link2, Forward, PencilLine, RefreshCw, Reply, RotateCcw } from "lucide-react";
import { useState, type ReactElement, type ReactNode } from "react";
import { useSpaceWindowStore } from "@/features/app-windows";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { HandOffDialog } from "./HandOffDialog";
import { buildPromptLink, PROMPT_LINK_MAX_PROMPT_LENGTH } from "@/shared/lib/prompt_links";
import { formatCost } from "@/features/agents/context-panel/chat_usage";
import { formatTokens, tookText } from "./meta/format";

export type AgentMessageToolProps = {
  conversationId?: string;
  engine?: string;
  message: GlobalAiMessage;
  text: string;
  working: boolean;
  retryPrompt?: string;
  resendable?: boolean;
  onRetry: (prompt: string) => void;
  onEdit?: (text: string) => void;
  onReply?: (quote: string, mine: boolean) => void;
};

export function AgentMessageFrame({
  live,
  render,
  ...props
}: AgentMessageToolProps & {
  live?: boolean;
  render: (bar: ReactNode, active: boolean) => ReactElement;
}) {
  const { message } = props;
  const state = message.state ?? "completed";
  const [handOff, setHandOff] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [contextOpen, setContextOpen] = useState(false);
  useSpaceWindowStore((store) => store.identity.key);
  const space = spacesGateway.maybe()?.sharedWindowSpace();
  if (live || state === "pending" || state === "streaming") return render(undefined, false);
  const tools = agentMessageTools(props, space ? () => setHandOff(true) : undefined);
  if (!tools.length) return render(undefined, false);
  return (
    <>
      <ContextMenu onOpenChange={setContextOpen}>
        <ContextMenuTrigger asChild>
          {render(
            <MessageTools tools={tools} open={menuOpen} onOpenChange={setMenuOpen} />,
            menuOpen || contextOpen,
          )}
        </ContextMenuTrigger>
        <ContextMenuContent aria-label="Message actions">
          <MessageToolRows tools={tools} />
        </ContextMenuContent>
      </ContextMenu>
      {handOff && space ? (
        <HandOffDialog space={space} draft={props.text} onClose={() => setHandOff(false)} />
      ) : null}
    </>
  );
}

function agentMessageTools(props: AgentMessageToolProps, handOff?: () => void): MessageTool[] {
  const { message, text } = props;
  const state = message.state ?? "completed";
  const user = message.role === "user";
  const tools: MessageTool[] = [];
  if (props.onReply && text)
    tools.push({
      id: "reply",
      icon: Reply,
      label: "Reply",
      quick: !(user && props.onEdit),
      onSelect: () => props.onReply?.(selectedTextIn(message.id) || text, user),
    });
  if (user && props.onEdit)
    tools.push({
      id: "edit",
      icon: PencilLine,
      label: "Edit message",
      quick: true,
      onSelect: () => props.onEdit?.(text),
    });
  if (text)
    tools.push({
      id: "copy",
      icon: Copy,
      label: "Copy text",
      onSelect: () => void navigator.clipboard.writeText(text),
    });
  if (user && state === "completed" && text.trim() && text.length <= PROMPT_LINK_MAX_PROMPT_LENGTH)
    tools.push(copyPromptLinkTool(text));
  if (text && handOff)
    tools.push({ id: "handoff", icon: Forward, label: "Hand off", onSelect: handOff });
  if (user && props.resendable)
    tools.push({
      id: "again",
      icon: RefreshCw,
      label: "Ask again",
      disabled: props.working,
      onSelect: () => props.onRetry(text),
    });
  if (state === "failed" && message.retryable && props.retryPrompt) {
    const prompt = props.retryPrompt;
    tools.push({
      id: "retry",
      icon: RotateCcw,
      label: "Try again",
      quick: true,
      disabled: props.working,
      onSelect: () => props.onRetry(prompt),
    });
  }
  return tools;
}

function copyPromptLinkTool(text: string): MessageTool {
  return {
    id: "copy-prompt-link",
    icon: Link2,
    label: "Copy prompt link",
    onSelect: async () => {
      try {
        await navigator.clipboard.writeText(buildPromptLink(text));
        notify({ message: "Link copied. Anyone with the link can read the prompt." });
      } catch {
        notify({ tone: "error", message: "Couldn’t copy the prompt link." });
      }
    },
  };
}

function selectedTextIn(messageId: string) {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount !== 1) return "";
  const origin = selection.getRangeAt(0).commonAncestorContainer;
  const element = origin.nodeType === 1 ? (origin as Element) : origin.parentElement;
  const message = element?.closest<HTMLElement>("[data-message-id]");
  return message?.dataset.messageId === messageId ? selection.toString().trim() : "";
}

export function replyDetails(message: GlobalAiMessage, when: string) {
  const usage = message.usage;
  const cost = usage?.costUsd;
  return [
    when,
    message.durationMs ? `worked for ${tookText(message.durationMs)}` : "",
    usage?.output ? tokenBreakdown(usage) : "",
    typeof cost === "number" && cost > 0 ? formatCost(cost) : "",
  ]
    .filter(Boolean)
    .join(", ");
}

function tokenBreakdown(usage: NonNullable<GlobalAiMessage["usage"]>) {
  return [
    usage.input ? `${formatTokens(usage.input)} in` : "",
    usage.output ? `${formatTokens(usage.output)} out` : "",
    usage.reasoning ? `${formatTokens(usage.reasoning)} reasoning` : "",
    usage.cacheRead ? `${formatTokens(usage.cacheRead)} cached` : "",
  ]
    .filter(Boolean)
    .join(", ");
}
