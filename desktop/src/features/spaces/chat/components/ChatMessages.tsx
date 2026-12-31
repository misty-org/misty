import type { FormEvent, ReactNode, Ref, RefObject, UIEventHandler } from "react";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

export type SpaceChatStarter = "mention" | "files" | "space";

export interface SpaceChatMessagesProps {
  onRetry?: (message: SpaceMessage) => void;
  error: string;
  loading: boolean;
  messages: SpaceMessage[];
  currentUserId?: string;
  isOwner: boolean;
  canWrite: boolean;
  canReact?: boolean;
  canCreateThreads?: boolean;
  editingMessageId: string;
  editingText: string;
  editSaving: boolean;
  spaceId: string;
  endRef: RefObject<HTMLDivElement | null>;
  scrollRef: Ref<HTMLDivElement>;
  onScroll: UIEventHandler<HTMLDivElement>;
  hasOlderMessages?: boolean;
  onJumpToMessage?: (messageId: string) => void;
  onEditingText: (value: string) => void;
  onCancelEditing: (messageId: string) => void;
  onSaveEdited: (event: FormEvent, message: SpaceMessage) => void;
  onReply: (messageId: string) => void;
  onToggleReaction: (message: SpaceMessage, emoji: string, reacted: boolean) => void;
  onBeginEditing: (message: SpaceMessage) => void;
  onDelete: (message: SpaceMessage) => void;
  onError: (message: string) => void;
  onReload: () => void;
  onStarter?: (starter: SpaceChatStarter) => void;
  myRoleIds?: string[];
  canManageMessages?: boolean;
  memberColors?: Map<string, string>;
  firstUnreadId?: string;
  channel?: { name: string; private: boolean; topic?: string };
  welcome?: ReactNode;
  selectingMessages?: boolean;
  selectedMessageIds?: ReadonlySet<string>;
  onBeginSelectMessages?: (messageId: string) => void;
  onToggleSelectMessage?: (messageId: string) => void;
}

export { DeleteMessageDialog } from "./DeleteMessageDialog";
