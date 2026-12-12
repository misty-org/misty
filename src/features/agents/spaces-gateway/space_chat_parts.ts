import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import type { ActionBarItem, AvatarSize } from "@misty/ui";
import type { useMuted } from "@/shared/lib/message_notices";
import { createPort } from "@/shared/lib/seams";
import type { SpaceInfo, SpaceMemberInfo } from "./spaces_gateway";

export interface ChatTyping {
  label: string;
  names: { userId: string; name: string }[];
  onTextInput(text: string): void;
  stop(): void;
}

interface ChatToggle {
  open: boolean;
  toggle(): void;
}

interface SpaceChatParts {
  ChatSearchBox(props: {
    value: string;
    onChange(value: string): void;
    onSearch(value: string): void;
    onClear(): void;
  }): ReactNode;
  ChatAvatar(props: { id: string; name: string; src?: string; size?: AvatarSize }): ReactNode;
  ChatMemberList(props: {
    space: SpaceInfo;
    spaceId: string;
    currentUserId?: string;
    visibleTo?(member: SpaceMemberInfo): boolean;
  }): ReactNode;
  ChatSearchHeader(props: {
    count?: number;
    newestFirst: boolean;
    onToggleOrder(): void;
    onClose?(): void;
  }): ReactNode;
  Highlighted(props: { text: string; terms: string[] }): ReactNode;
  PinnedHeaderBar(props: { count: number; onClose(): void }): ReactNode;
  chatBarActions(parts: {
    mute: ActionBarItem;
    pinned: ActionBarItem;
    members: ActionBarItem;
    extra?: ActionBarItem[];
    more?: ReactNode;
  }): ActionBarItem[];
  chatMuteItem(mute: ReturnType<typeof useMuted>): ActionBarItem;
  chatPinnedItem(props: ChatToggle): ActionBarItem;
  chatMembersItem(props: ChatToggle & { label?: string; icon?: LucideIcon }): ActionBarItem;
  useMemberPicture(userId: string, version?: number): string | null;
  useChatTyping(options: {
    spaceId: string;
    conversationId: string;
    threadId?: string;
    currentUserId?: string;
    members: SpaceMemberInfo[];
  }): ChatTyping;
}

export const spaceChatParts = createPort<SpaceChatParts>("a Space chat's parts for agent channels");

export function useMemberPicture(userId: string, version?: number) {
  const usePicture = spaceChatParts.get().useMemberPicture;
  return usePicture(userId, version);
}

export function useChatTyping(options: Parameters<SpaceChatParts["useChatTyping"]>[0]) {
  const useTyping = spaceChatParts.get().useChatTyping;
  return useTyping(options);
}
