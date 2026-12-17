import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  AddReactionButton,
  ChannelReactions,
  IconButton,
  ReactionChip,
  MessageToolRows,
  MessageTools,
  notify,
  type MessageTool,
} from "@misty/ui";
import {
  Copy,
  Link2,
  Forward,
  MessagesSquare,
  PencilLine,
  Pin,
  PinOff,
  Redo2,
  RefreshCw,
  Reply,
  RotateCcw,
  SmilePlus,
  ThumbsDown,
  Trash2,
  ThumbsUp,
  Undo2,
} from "lucide-react";
import { useContext, useState, type ReactElement, type ReactNode } from "react";
import { SharedThreadToolsContext, type SharedThreadTools } from "./shared_thread_tools";
import { useSpaceWindowStore } from "@/features/app-windows";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { reactionPicker } from "@/shared/lib/reaction_picker";
import { deleteMessage, toggleMessagePin, toggleMessageReaction } from "./agent_message_marks";
import { HandOffDialog } from "./HandOffDialog";
import { useMessageDelete } from "./MessageDeleteHost";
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
  render: (bar: ReactNode, active: boolean, reactions?: ReactNode) => ReactElement;
}) {
  const { message } = props;
  const state = message.state ?? "completed";
  const [handOff, setHandOff] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [contextOpen, setContextOpen] = useState(false);
  useSpaceWindowStore((store) => store.identity.key);
  const space = spacesGateway.maybe()?.sharedWindowSpace();
  const confirmDelete = useMessageDelete();
  const [pickerOpen, setPickerOpen] = useState(false);
  const shared = useContext(SharedThreadToolsContext);
  if (live || state === "pending" || state === "streaming") return render(undefined, false);
  const tools = agentMessageTools(props, {
    shared,
    handOff: space ? () => setHandOff(true) : undefined,
    react: () => setPickerOpen(true),
    remove: () =>
      void confirmDelete?.({
        title: "Delete this message?",
        what: "It is removed from this chat and can't be brought back.",
        onConfirm: () => {
          if (props.conversationId) deleteMessage(props.conversationId, message.id);
        },
      }),
  });
  if (!tools.length) return render(undefined, false);
  const conversationId = props.conversationId;
  const react = (emoji: string) =>
    conversationId && toggleMessageReaction(conversationId, message.id, emoji);
  const Picker = shared ? null : reactionPicker();
  const picker =
    conversationId && Picker ? (
      <Picker
        side="left"
        align="start"
        open={pickerOpen}
        onOpenChange={setPickerOpen}
        onSelect={react}
      >
        <IconButton label="Add reaction" aria-pressed={pickerOpen}>
          <SmilePlus />
        </IconButton>
      </Picker>
    ) : undefined;
  const reactions = message.reactions?.length ? (
    <ChannelReactions
      add={
        conversationId && Picker ? (
          <Picker side="right" align="start" onSelect={react}>
            <AddReactionButton />
          </Picker>
        ) : undefined
      }
    >
      {message.reactions.map((emoji) => (
        <ReactionChip key={emoji} emoji={emoji} count={1} mine onToggle={() => react(emoji)} />
      ))}
    </ChannelReactions>
  ) : undefined;
  return (
    <>
      <ContextMenu onOpenChange={setContextOpen}>
        <ContextMenuTrigger asChild>
          {render(
            <MessageTools tools={tools} lead={picker} open={menuOpen} onOpenChange={setMenuOpen} />,
            menuOpen || contextOpen || pickerOpen,
            reactions,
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

function agentMessageTools(
  props: AgentMessageToolProps,
  extra: {
    handOff?: () => void;
    react: () => void;
    remove: () => void;
    shared?: SharedThreadTools | null;
  },
): MessageTool[] {
  if (extra.shared) return sharedMessageTools(props, extra.shared, extra.handOff);
  const { message, text } = props;
  const state = message.state ?? "completed";
  const user = message.role === "user";
  const tools: MessageTool[] = [];
  if (props.conversationId && state === "completed")
    tools.push({ id: "react", icon: SmilePlus, label: "Add reaction", onSelect: extra.react });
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
  if (props.conversationId && state === "completed") {
    const conversationId = props.conversationId;
    tools.push({
      id: "pin",
      icon: message.pinnedAt ? PinOff : Pin,
      label: message.pinnedAt ? "Unpin message" : "Pin message",
      onSelect: () => toggleMessagePin(conversationId, message.id),
    });
  }
  if (text)
    tools.push({
      id: "copy",
      icon: Copy,
      label: "Copy text",
      onSelect: () => void navigator.clipboard.writeText(text),
    });
  if (user && state === "completed" && text.trim() && text.length <= PROMPT_LINK_MAX_PROMPT_LENGTH)
    tools.push(copyPromptLinkTool(text));
  if (text && extra.handOff)
    tools.push({ id: "handoff", icon: Forward, label: "Hand off", onSelect: extra.handOff });
  if (!user && message.invocationId && props.conversationId && state === "completed") {
    const conversationId = props.conversationId;
    const rate = (rating: "good" | "bad") =>
      rateMessage(conversationId, message.id, message.rating === rating ? undefined : rating);
    tools.push(
      {
        id: "good",
        icon: ThumbsUp,
        label: "Good response",
        pressed: message.rating === "good",
        onSelect: () => rate("good"),
      },
      {
        id: "bad",
        icon: ThumbsDown,
        label: "Bad response",
        pressed: message.rating === "bad",
        onSelect: () => rate("bad"),
      },
    );
  }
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
  if (props.conversationId && state !== "pending" && state !== "streaming")
    tools.push({
      id: "delete",
      icon: Trash2,
      label: "Delete message",
      danger: true,
      disabled: props.working,
      onSelect: extra.remove,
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

function sharedMessageTools(
  props: AgentMessageToolProps,
  shared: SharedThreadTools,
  handOff?: () => void,
): MessageTool[] {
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
  if (shared.createThread && state === "completed" && text) {
    const create = shared.createThread;
    tools.push({
      id: "thread",
      icon: MessagesSquare,
      label: "Create thread",
      quick: true,
      onSelect: () => create(message, text),
    });
  }
  if (shared.pin && state !== "pending" && state !== "streaming") {
    const pin = shared.pin;
    tools.push({
      id: "pin",
      icon: message.pinnedAt ? PinOff : Pin,
      label: message.pinnedAt ? "Unpin message" : "Pin message",
      onSelect: () => pin(message, !message.pinnedAt),
    });
  }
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
  const move =
    !user && state !== "pending" && state !== "streaming" ? shared.turnMove?.(message) : undefined;
  if (move)
    tools.push({
      id: move.back ? "rewind" : "forward",
      icon: move.back ? Undo2 : Redo2,
      label: move.back ? "Rewind to here" : "Forward to here",
      disabled: Boolean(move.reason),
      reason: move.reason,
      onSelect: move.run,
    });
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

function rateMessage(conversationId: string, messageId: string, rating?: "good" | "bad") {
  useMistyStore.setState((state) => ({
    conversations: state.conversations.map((conversation) =>
      conversation.id === conversationId
        ? {
            ...conversation,
            messages: conversation.messages.map((item) =>
              item.id === messageId ? { ...item, rating } : item,
            ),
          }
        : conversation,
    ),
  }));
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
