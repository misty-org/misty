import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import {
  Checkbox,
  ConfirmDeleteDialog,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MessageToolRows,
  MessageTools,
  Text,
  notify,
  type MessageTool,
} from "@misty-ui/desktop";
import {
  ArrowUp,
  Copy,
  GitFork,
  Link2,
  MessageSquarePlus,
  MessagesSquare,
  PencilLine,
  RefreshCw,
  Reply,
  Square,
  Trash2,
  Volume2,
} from "lucide-react";
import {
  createContext,
  useContext,
  useEffect,
  useState,
  type ReactElement,
  type ReactNode,
} from "react";
import {
  buildPromptLink,
  PROMPT_LINK_MAX_PROMPT_LENGTH,
} from "@misty/agent-kit/conversation/promptLink";
import {
  ensureReadAloudProbed,
  stopReadAloud,
  stopReadAloudForConversation,
  toggleReadAloud,
  useIsReadingMessage,
  useReadAloudAvailable,
} from "./readAloud";

export interface TurnTruncatePreview {
  /** Number of turns strictly after the target turn that will also be removed. */
  laterTurnCount: number;
  /** Total turns removed including the target turn itself. */
  removedTurnCount: number;
  /** Files modified across the affected turns that have un-reverted snapshots. */
  changedFileCount: number;
  /** Space Library artifacts modified across the affected turns with snapshots. */
  changedArtifactCount: number;
  /** Whether any affected turn has an un-reverted snapshot on this computer. */
  hasSnapshots: boolean;
}

export interface MessageTurnActions {
  inspectTurnImpact?(message: GlobalAiMessage): Promise<TurnTruncatePreview>;
  onEditTurn?(
    message: GlobalAiMessage,
    nextText: string,
    options: { revertFiles: boolean; revertArtifacts: boolean },
  ): Promise<void>;
  onDeleteTurn?(
    message: GlobalAiMessage,
    options: { revertFiles: boolean; revertArtifacts: boolean },
  ): Promise<void>;
  onAskSideQuestion?(message?: GlobalAiMessage): void;
}

export const MessageTurnActionsContext = createContext<MessageTurnActions | undefined>(undefined);

export function MessageTurnActionsProvider({
  value,
  children,
}: {
  value: MessageTurnActions | undefined;
  children: ReactNode;
}) {
  return (
    <MessageTurnActionsContext.Provider value={value}>
      {children}
    </MessageTurnActionsContext.Provider>
  );
}

export function useMessageTurnActions(): MessageTurnActions | undefined {
  return useContext(MessageTurnActionsContext);
}

export type AgentMessageToolProps = {
  conversationId?: string;
  engine?: string;
  message: GlobalAiMessage;
  text: string;
  working: boolean;
  /** What a reply answered, when it can be asked again. */
  retryPrompt?: string;
  resendable?: boolean;
  /** True when the message belongs to another person in a shared chat. */
  someoneElse?: boolean;
  onRetry: (prompt: string) => void;
  /** Puts a message back in the message box, to change it and send it again. */
  onEdit?: (text: string) => void;
  /** Starts in-place message editing (CHAT-20) when backed by turn truncation. */
  onStartInlineEdit?: () => void;
  onReply?: (quote: string, mine: boolean) => void;
  /** Starts another thread about a message. */
  onNewThread?: (quote: string) => void;
  /** Forks the conversation into a new thread starting from this finished reply. */
  onFork?: (message: GlobalAiMessage) => void;
  /** Deletes this message and every turn after it (CHAT-21). */
  onDelete?: (message: GlobalAiMessage) => void;
  /** Opens a side question seeded up to this message (CHAT-23). */
  onAskSideQuestion?: (message: GlobalAiMessage) => void;
};

function deleteSummaryLine(impact: TurnTruncatePreview | null): string {
  if (!impact || impact.laterTurnCount <= 0) {
    return "This message and its reply will be removed from this conversation. This can’t be undone.";
  }
  const later =
    impact.laterTurnCount === 1 ? "1 later turn" : `${impact.laterTurnCount} later turns`;
  return `This message, its reply, and ${later} will be removed from this conversation. This can’t be undone.`;
}

export function AgentMessageFrame({
  live,
  editing,
  render,
  ...props
}: AgentMessageToolProps & {
  live?: boolean;
  editing?: boolean;
  render: (bar: ReactNode, active: boolean) => ReactElement;
}) {
  const { message } = props;
  const state = message.state ?? "completed";
  const [contextOpen, setContextOpen] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteImpact, setDeleteImpact] = useState<TurnTruncatePreview | null>(null);
  const [revertFiles, setRevertFiles] = useState(false);
  const [revertArtifacts, setRevertArtifacts] = useState(true);

  const turnActions = useMessageTurnActions();
  const readAloudAvailable = useReadAloudAvailable();
  const readingThis = useIsReadingMessage(message.id);

  // Lazily probe on-device voices once an assistant reply renders.
  useEffect(() => {
    if (!live && message.role === "assistant" && state === "completed") {
      ensureReadAloudProbed();
    }
  }, [live, message.role, state]);

  // Stop playback when this message unmounts (e.g. closing or switching conversations).
  useEffect(() => {
    if (!readingThis) return;
    return () => {
      void stopReadAloud();
    };
  }, [readingThis]);

  // Stop playback when a new reply starts arriving in this conversation.
  useEffect(() => {
    if (props.working && props.conversationId) {
      stopReadAloudForConversation(props.conversationId);
    }
  }, [props.conversationId, props.working]);

  const requestDelete = () => {
    if (props.onDelete) {
      props.onDelete(message);
      return;
    }
    if (!turnActions?.onDeleteTurn) return;
    setDeleteImpact(null);
    setRevertFiles(false);
    setRevertArtifacts(true);
    setDeleteOpen(true);
    if (turnActions.inspectTurnImpact) {
      void turnActions
        .inspectTurnImpact(message)
        .then((impact) => setDeleteImpact(impact))
        .catch(() => undefined);
    }
  };

  if (live || editing || state === "pending" || state === "streaming") {
    return render(undefined, false);
  }

  const canDelete = !props.someoneElse && Boolean(props.onDelete || turnActions?.onDeleteTurn);
  const askSide = props.onAskSideQuestion ?? turnActions?.onAskSideQuestion;

  const tools = agentMessageTools({
    ...props,
    readAloudAvailable,
    readingThis,
    canDelete,
    onRequestDelete: requestDelete,
    onAskSideQuestion: askSide,
  });

  if (!tools.length) return render(undefined, false);

  const fileCount = deleteImpact?.changedFileCount ?? 0;
  const artifactCount = deleteImpact?.changedArtifactCount ?? 0;

  return (
    <>
      <ContextMenu onOpenChange={setContextOpen}>
        <ContextMenuTrigger asChild>
          {render(<MessageTools tools={tools} />, contextOpen)}
        </ContextMenuTrigger>
        <ContextMenuContent aria-label="Message actions">
          <MessageToolRows tools={tools} />
        </ContextMenuContent>
      </ContextMenu>
      {deleteOpen && turnActions?.onDeleteTurn ? (
        <ConfirmDeleteDialog
          open={deleteOpen}
          onOpenChange={setDeleteOpen}
          title="Delete this message and later replies?"
          what={deleteSummaryLine(deleteImpact)}
          confirmLabel="Delete"
          onConfirm={async () => {
            await turnActions.onDeleteTurn?.(message, {
              revertFiles: Boolean(deleteImpact?.hasSnapshots && revertFiles),
              revertArtifacts: Boolean(
                deleteImpact?.hasSnapshots && revertFiles && artifactCount > 0 && revertArtifacts,
              ),
            });
          }}
        >
          {deleteImpact?.hasSnapshots ? (
            <div className="flex min-w-0 flex-col gap-2">
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={revertFiles}
                  onCheckedChange={(checked) => setRevertFiles(Boolean(checked))}
                />
                <Text as="span" bare size="meta" tone="default" wrap>
                  {fileCount > 0
                    ? `Also revert ${fileCount === 1 ? "1 file" : `${fileCount} files`} changed in deleted turns`
                    : `Also revert ${artifactCount === 1 ? "1 artifact" : `${artifactCount} artifacts`} changed in deleted turns`}
                </Text>
              </label>
              {revertFiles && fileCount > 0 && artifactCount > 0 ? (
                <label className="flex items-center gap-2 pl-6">
                  <Checkbox
                    checked={revertArtifacts}
                    onCheckedChange={(checked) => setRevertArtifacts(Boolean(checked))}
                  />
                  <Text as="span" bare size="meta" tone="default" wrap>
                    {artifactCount === 1
                      ? "Also revert 1 artifact"
                      : `Also revert ${artifactCount} artifacts`}
                  </Text>
                </label>
              ) : null}
            </div>
          ) : null}
        </ConfirmDeleteDialog>
      ) : null}
    </>
  );
}

function agentMessageTools(
  props: AgentMessageToolProps & {
    readAloudAvailable: boolean;
    readingThis: boolean;
    canDelete: boolean;
    onRequestDelete: () => void;
  },
): MessageTool[] {
  const { message, text } = props;
  const state = message.state ?? "completed";
  const user = message.role === "user";
  const canEdit = Boolean(user && (props.onStartInlineEdit || props.onEdit) && text);
  const tools: MessageTool[] = [];

  if (props.onReply && text)
    tools.push({
      id: "reply",
      icon: Reply,
      label: "Reply",
      quick: !(user && canEdit),
      onSelect: () => props.onReply?.(selectedTextIn(message.id) || text, user),
    });

  if (canEdit)
    tools.push({
      id: "edit",
      icon: PencilLine,
      label: "Edit and send again",
      quick: true,
      disabled: Boolean(props.onStartInlineEdit && props.working),
      reason: "Wait for the turn to end",
      onSelect: () => {
        if (props.onStartInlineEdit) props.onStartInlineEdit();
        else props.onEdit?.(text);
      },
    });

  if (!user && state === "completed" && props.onFork)
    tools.push({
      id: "fork",
      icon: GitFork,
      label: "Fork conversation",
      quick: true,
      onSelect: () => props.onFork?.(message),
    });

  if (props.onNewThread && text)
    tools.push({
      id: "thread",
      icon: MessageSquarePlus,
      label: "New thread from this",
      quick: !user && !props.onFork,
      onSelect: () => props.onNewThread?.(selectedTextIn(message.id) || text),
    });

  if (props.onAskSideQuestion && state === "completed" && text)
    tools.push({
      id: "side-question",
      icon: MessagesSquare,
      label: "Ask a side question",
      onSelect: () => props.onAskSideQuestion?.(message),
    });

  if (text)
    tools.push({
      id: "copy",
      icon: Copy,
      label: "Copy text",
      quick: true,
      onSelect: () => void navigator.clipboard.writeText(text),
    });

  if (!user && state === "completed" && text && props.readAloudAvailable)
    tools.push({
      id: "read-aloud",
      icon: props.readingThis ? Square : Volume2,
      label: props.readingThis ? "Stop reading" : "Read reply aloud",
      quick: true,
      onSelect: () =>
        void toggleReadAloud({
          messageId: message.id,
          conversationId: props.conversationId,
          text,
        }),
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

  if (props.canDelete && text)
    tools.push({
      id: "delete",
      icon: Trash2,
      label: "Delete message",
      danger: true,
      disabled: props.working,
      reason: "Wait for the turn to end",
      onSelect: props.onRequestDelete,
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
