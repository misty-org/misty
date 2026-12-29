import type { GlobalAiMessage } from "@misty/work/conversation/conversation_types";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MessageToolRows,
  MessageTools,
  notify,
  type MessageTool,
} from "@misty/ui";
import {
  ArrowUp,
  Copy,
  Link2,
  MessageSquarePlus,
  PencilLine,
  RefreshCw,
  Reply,
} from "lucide-react";
import { useState, type ReactElement, type ReactNode } from "react";
import {
  buildPromptLink,
  PROMPT_LINK_MAX_PROMPT_LENGTH,
} from "@misty/work/conversation/prompt_link";

export type AgentMessageToolProps = {
  conversationId?: string;
  engine?: string;
  message: GlobalAiMessage;
  text: string;
  working: boolean;
  /** What a reply answered, when it can be asked again. */
  retryPrompt?: string;
  resendable?: boolean;
  onRetry: (prompt: string) => void;
  /** Puts a message back in the message box, to change it and send it again. */
  onEdit?: (text: string) => void;
  onReply?: (quote: string, mine: boolean) => void;
  /** Starts another thread about a message. */
  onNewThread?: (quote: string) => void;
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
  const [contextOpen, setContextOpen] = useState(false);
  if (live || state === "pending" || state === "streaming") return render(undefined, false);
  const tools = agentMessageTools(props);
  if (!tools.length) return render(undefined, false);
  return (
    <ContextMenu onOpenChange={setContextOpen}>
      <ContextMenuTrigger asChild>
        {render(<MessageTools tools={tools} />, contextOpen)}
      </ContextMenuTrigger>
      <ContextMenuContent aria-label="Message actions">
        <MessageToolRows tools={tools} />
      </ContextMenuContent>
    </ContextMenu>
  );
}

function agentMessageTools(props: AgentMessageToolProps): MessageTool[] {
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
  if (user && props.onEdit && text)
    tools.push({
      id: "edit",
      icon: PencilLine,
      label: "Edit and send again",
      quick: true,
      onSelect: () => props.onEdit?.(text),
    });
  if (props.onNewThread && text)
    tools.push({
      id: "thread",
      icon: MessageSquarePlus,
      label: "New thread from this",
      quick: !user,
      onSelect: () => props.onNewThread?.(selectedTextIn(message.id) || text),
    });
  if (text)
    tools.push({
      id: "copy",
      icon: Copy,
      label: "Copy text",
      quick: true,
      onSelect: () => void navigator.clipboard.writeText(text),
    });
  if (user && state === "completed" && text.trim() && text.length <= PROMPT_LINK_MAX_PROMPT_LENGTH)
    tools.push(copyPromptLinkTool(text));
  // A failed reply has its own Try again.
  const again = user ? (props.resendable ? text : "") : state === "failed" ? "" : props.retryPrompt;
  if (again)
    tools.push({
      id: "again",
      icon: RefreshCw,
      label: "Ask again",
      quick: user,
      disabled: props.working,
      reason: "Wait for the turn to end",
      onSelect: () => props.onRetry(again),
    });
  if (!user && text)
    tools.push({
      id: "start",
      icon: ArrowUp,
      label: "Scroll to its start",
      quick: true,
      onSelect: () => scrollToStart(message.id),
    });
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

function scrollToStart(messageId: string) {
  const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  document
    .querySelector(`[data-message-id="${CSS.escape(messageId)}"]`)
    ?.scrollIntoView({ block: "start", behavior: still ? "auto" : "smooth" });
}

function selectedTextIn(messageId: string) {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount !== 1) return "";
  const origin = selection.getRangeAt(0).commonAncestorContainer;
  const element = origin.nodeType === 1 ? (origin as Element) : origin.parentElement;
  const message = element?.closest<HTMLElement>("[data-message-id]");
  return message?.dataset.messageId === messageId ? selection.toString().trim() : "";
}
