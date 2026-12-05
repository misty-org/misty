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
import { say, stopSaying, useSpeechSupport } from "@/features/voice";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import {
  Copy,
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
  Square,
  ThumbsDown,
  Trash2,
  ThumbsUp,
  Undo2,
  Volume2,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactElement, type ReactNode } from "react";
import { useSpaceWindowStore } from "@/features/app-windows";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { reactionPicker } from "@/shared/lib/reaction_picker";
import { deleteMessage, toggleMessagePin, toggleMessageReaction } from "./agent_message_marks";
import { HandOffDialog } from "./HandOffDialog";
import { useMessageDelete } from "./MessageDeleteHost";
import { formatCost } from "@/features/agents/context-panel/chat_usage";
import { formatTokens, tookText } from "./meta/format";
import { createThreadFrom } from "./side_thread";
import { forwardThread, rewindThread, useThreadTurns, type ThreadTurns } from "./thread_rewind";
import {
  offers,
  useEngineConcepts,
  type EngineConcepts,
} from "@/features/agents/engines/engine_concepts";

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
  const user = message.role === "user";
  const [handOff, setHandOff] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [contextOpen, setContextOpen] = useState(false);
  useSpaceWindowStore((store) => store.identity.key);
  const space = spacesGateway.maybe()?.sharedWindowSpace();
  const speech = useReadAloud(props.text, user ? undefined : props.conversationId);
  const threadTurns = useThreadTurns((store) =>
    props.conversationId ? store.byThread[props.conversationId] : undefined,
  );
  const moving = useThreadTurns((store) =>
    props.conversationId ? Boolean(store.moving[props.conversationId]) : false,
  );
  const concepts = useEngineConcepts(props.engine);
  const confirmDelete = useMessageDelete();
  const [pickerOpen, setPickerOpen] = useState(false);
  if (live || state === "pending" || state === "streaming") return render(undefined, false);
  const tools = agentMessageTools(props, {
    speech,
    threadTurns,
    moving,
    concepts,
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
  const Picker = reactionPicker();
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
    speech: ReturnType<typeof useReadAloud>;
    handOff?: () => void;
    react: () => void;
    remove: () => void;
    threadTurns?: ThreadTurns;
    moving?: boolean;
    concepts?: EngineConcepts;
  },
): MessageTool[] {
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
  if (
    props.conversationId &&
    state === "completed" &&
    (!user || text) &&
    offers(extra.concepts, "fork_at_turn")
  ) {
    const conversationId = props.conversationId;
    tools.push({
      id: "thread",
      icon: MessagesSquare,
      label: "Create thread",
      quick: true,
      onSelect: () => void createThreadFrom(conversationId, message.id),
    });
  }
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
  if (text && extra.speech)
    tools.push({
      id: "read",
      icon: extra.speech.speaking ? Square : Volume2,
      label: extra.speech.speaking ? "Stop reading" : "Read aloud",
      onSelect: extra.speech.toggle,
    });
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
  const turn = extra.threadTurns?.turns.find((item) => item.runId === message.invocationId);
  if (
    !user &&
    turn &&
    extra.threadTurns &&
    offers(extra.concepts, "rewind") &&
    props.conversationId &&
    turn.n !== extra.threadTurns.current
  ) {
    const conversationId = props.conversationId;
    const back = turn.n < extra.threadTurns.current;
    tools.push({
      id: back ? "rewind" : "forward",
      icon: back ? Undo2 : Redo2,
      label: back ? "Rewind to here" : "Forward to here",
      disabled: props.working || extra.moving,
      onSelect: () =>
        void (back ? rewindThread : forwardThread)(conversationId, turn.n).catch((error: unknown) =>
          notify({
            message: error instanceof Error ? error.message : String(error),
            tone: "error",
          }),
        ),
    });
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
  const message = document.querySelector(`[data-message-id="${CSS.escape(messageId)}"]`);
  if (!selection || selection.isCollapsed || !message) return "";
  const range = selection.getRangeAt(0);
  return message.contains(range.commonAncestorContainer) ? selection.toString().trim() : "";
}

function useReadAloud(text: string, conversationId?: string) {
  const support = useSpeechSupport();
  const voice = useMistyStore((state) => {
    const agentId = state.conversations.find((chat) => chat.id === conversationId)?.agentId;
    return usePersonalAgentsStore.getState().agents.find((agent) => agent.id === agentId)?.voice;
  });
  const [speaking, setSpeaking] = useState(false);
  const reading = useRef(false);
  useEffect(
    () => () => {
      if (reading.current) void stopSaying();
    },
    [],
  );
  if (!support?.speaking) return null;
  return {
    speaking,
    toggle: () => {
      if (speaking) {
        void stopSaying();
        return;
      }
      reading.current = true;
      setSpeaking(true);
      void say(plainText(text), voice || undefined)
        .catch((reason: unknown) => notify({ message: String(reason), tone: "error" }))
        .finally(() => {
          reading.current = false;
          setSpeaking(false);
        });
    },
  };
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

function plainText(markdown: string) {
  return markdown
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/`([^`]*)`/g, "$1")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/^\s{0,3}(#{1,6}|>|[-*+]|\d+\.)\s+/gm, "")
    .replace(/[*_~]{1,3}([^*_~]+)[*_~]{1,3}/g, "$1");
}
