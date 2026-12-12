import type {
  CreateSpaceRequest,
  CreateSpaceResult,
  Space,
  SpaceInvitation,
  SpaceMember,
  SpaceMessage,
  SpaceNode,
} from "@/features/spaces/api/dto/entities";
import type { SpaceMessageHistory } from "@/features/spaces/chat/use_space_message_spans_store";
import type { SpacePresenceViewer } from "./realtime_types";

export interface SpacesStore {
  spaces: Space[];
  invitations: SpaceInvitation[];
  membersBySpace: Record<string, SpaceMember[]>;
  messagesBySpace: Record<string, SpaceMessage[]>;
  messageLoadingBySpace: Record<string, boolean>;
  messageErrorsBySpace: Record<string, string>;
  messageHistoryBySpace: Record<string, SpaceMessageHistory>;
  nodesBySpace: Record<string, SpaceNode[]>;
  presenceBySpace: Record<string, SpacePresenceViewer[]>;
  typingByConversation: Record<string, Record<string, number>>;
  snapshotReady: boolean;
  referenceOnly: boolean;
  loading: boolean;
  sending: boolean;
  error: string | null;
  load: (options?: { force?: boolean; accountId?: string }) => Promise<void>;
  loadSpace: (spaceId: string) => Promise<void>;
  loadMessages: (spaceId: string) => Promise<void>;
  loadOlderMessages: (spaceId: string) => Promise<void>;
  loadNodes: (spaceId: string) => Promise<void>;
  loadMembers: (spaceId: string) => Promise<void>;
  createSpace: (request: CreateSpaceRequest) => Promise<CreateSpaceResult>;
  renameSpace: (spaceId: string, name: string) => Promise<Space>;
  invite: (spaceId: string, email: string) => Promise<string>;
  respondInvite: (inviteId: string, accept: boolean) => Promise<"joined" | "pending" | "declined">;
  removeMember: (spaceId: string, userId: string) => Promise<void>;
  leaveSpace: (spaceId: string, beforeDrop?: () => void) => Promise<void>;
  transferOwner: (spaceId: string, userId: string) => Promise<void>;
  deleteSpace: (spaceId: string, confirmation: string, beforeDrop?: () => void) => Promise<void>;
  sendMessage: (
    spaceId: string,
    text: string,
    artifactIds?: string[],
    attachmentIds?: string[],
    replyToMessageId?: string,
    optimisticMessage?: SpaceMessage,
  ) => Promise<SpaceMessage | undefined>;
  updateMessage: (
    spaceId: string,
    messageId: string,
    text: string,
    artifactIds?: string[],
    content?: SpaceMessage["content"],
  ) => Promise<void>;
  deleteMessage: (spaceId: string, messageId: string) => Promise<void>;
  toggleMessageReaction: (
    spaceId: string,
    messageId: string,
    emoji: string,
    reacted: boolean,
  ) => Promise<void>;
  markRead: (spaceId: string, seq: number) => Promise<void>;
  openNode: (spaceId: string, nodeId: string, disposition?: "open" | "download") => Promise<void>;
  connectRealtime: (accountId: string) => Promise<void>;
  disconnectRealtime: () => void;
  setViewingSpace: (spaceId: string) => void;
  sendTyping: (spaceId: string, conversationId: string, active: boolean, threadId?: string) => void;
  clearError: () => void;
}
