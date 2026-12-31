import {
  AlarmClock,
  Bookmark,
  Bot,
  CheckSquare,
  Copy,
  Flag,
  Forward,
  Link2,
  ListTodo,
  MailOpen,
  MessagesSquare,
  Pencil,
  Reply,
  SmilePlus,
  Trash2,
} from "lucide-react";
import { notify, type MessageTool } from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import { holdChatReadReceipt } from "@/features/spaces/chat/hooks/useChatReadReceipts";
import { reloadSpaceConversations } from "@/features/spaces/chat/spaceConversationsResource";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { conversationPath, spaceChatPath } from "@/features/spaces/chat/chatRoute";

export function buildMessageRowTools(opts: {
  spaceId: string;
  message: SpaceMessage;
  currentUserId?: string;
  canWrite: boolean;
  canReact: boolean;
  canEdit: boolean;
  canDelete: boolean;
  canThread: boolean;
  sent: boolean;
  hasOwnBots: boolean;
  selectingMessages?: boolean;
  pin?: MessageTool | null;
  onReply: (id: string) => void;
  onEdit: () => void;
  onOpenThread: () => void;
  onOpenPicker: () => void;
  onOpenForward: () => void;
  onOpenRemind: () => void;
  onOpenMakeTask: () => void;
  onOpenBotDialog: () => void;
  onOpenReport: () => void;
  onBeginSelect?: (id: string) => void;
  onDelete: (message: SpaceMessage) => void;
  onError: (msg: string) => void;
}): MessageTool[] {
  const { spaceId, message } = opts;
  const copy = () =>
    void navigator.clipboard
      .writeText(
        message.content.map((span) => (span.type === "text" ? span.text : span.label)).join(""),
      )
      .catch(() => opts.onError("Could not copy this message. Try selecting its text."));
  const copyLink = () => {
    const base = message.conversation_id
      ? conversationPath(spaceId, { id: message.conversation_id })
      : spaceChatPath(spaceId);
    const link = `${base}${base.includes("?") ? "&" : "?"}message=${encodeURIComponent(message.id)}`;
    void navigator.clipboard
      .writeText(link)
      .then(() => notify({ message: "Message link copied." }))
      .catch(() => opts.onError("Could not copy the message link."));
  };

  const tools: MessageTool[] = [];
  if (opts.canReact)
    tools.push({
      id: "react",
      icon: SmilePlus,
      label: "Add reaction",
      onSelect: opts.onOpenPicker,
    });
  if (opts.canWrite)
    tools.push({
      id: "reply",
      icon: Reply,
      label: "Reply",
      quick: !opts.canEdit,
      onSelect: () => opts.onReply(message.id),
    });
  if (opts.canEdit)
    tools.push({
      id: "edit",
      icon: Pencil,
      label: "Edit message",
      quick: true,
      onSelect: opts.onEdit,
    });
  if (opts.sent && opts.canThread)
    tools.push({
      id: "thread",
      icon: MessagesSquare,
      label: message.reply_count ? "Open thread" : "Create thread",
      quick: true,
      onSelect: opts.onOpenThread,
    });
  if (opts.pin) tools.push(opts.pin);
  if (opts.sent) {
    tools.push({ id: "forward", icon: Forward, label: "Forward", onSelect: opts.onOpenForward });
    tools.push({ id: "copy-link", icon: Link2, label: "Copy link", onSelect: copyLink });
    tools.push({
      id: "save",
      icon: Bookmark,
      label: "Save for later",
      onSelect: () => {
        void spacesAPI
          .saveMessage(spaceId, message.id)
          .then(() => {
            notify({
              message: "Saved to Later in your Inbox.",
              action: {
                label: "Undo",
                onSelect: () => {
                  void spacesAPI.unsaveMessage(message.id).catch(() => undefined);
                },
              },
            });
          })
          .catch(() => notify({ message: "Could not save this message.", tone: "error" }));
      },
    });
    tools.push({
      id: "unread",
      icon: MailOpen,
      label: "Mark unread from here",
      onSelect: () => {
        const convId = message.conversation_id ?? "";
        holdChatReadReceipt(spaceId, convId);
        void spacesAPI
          .markUnreadFromMessage(spaceId, message.id)
          .then(() => {
            void reloadSpaceConversations(spaceId).catch(() => undefined);
            notify({ message: "Marked unread from this message." });
          })
          .catch(() => notify({ message: "Could not mark unread from here.", tone: "error" }));
      },
    });
    tools.push({ id: "remind", icon: AlarmClock, label: "Remind me", onSelect: opts.onOpenRemind });
    tools.push({
      id: "make-task",
      icon: ListTodo,
      label: "Make a task",
      onSelect: opts.onOpenMakeTask,
    });
    if (opts.hasOwnBots) {
      tools.push({
        id: "send-to-bot",
        icon: Bot,
        label: "Send to Bot",
        onSelect: opts.onOpenBotDialog,
      });
    }
  }
  tools.push({ id: "copy", icon: Copy, label: "Copy text", onSelect: copy });
  if (opts.sent && opts.currentUserId && message.sender_user_id !== opts.currentUserId) {
    tools.push({
      id: "report",
      icon: Flag,
      label: "Report message",
      danger: true,
      onSelect: opts.onOpenReport,
    });
  }
  if (opts.canDelete) {
    if (opts.sent && !opts.selectingMessages && opts.onBeginSelect) {
      tools.push({
        id: "select",
        icon: CheckSquare,
        label: "Select messages",
        onSelect: () => opts.onBeginSelect?.(message.id),
      });
    }
    tools.push({
      id: "delete",
      icon: Trash2,
      label: "Delete message",
      danger: true,
      onSelect: () => opts.onDelete(message),
    });
  }
  return tools;
}
