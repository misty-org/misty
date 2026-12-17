import type { ReactNode } from "react";
import {
  Bell,
  BellOff,
  MessagesSquare,
  Pin,
  TextSearch,
  Users,
  type LucideIcon,
} from "lucide-react";
import { IconButton, IndicatorDot, type ActionBarItem } from "@misty/ui";
import { chatCallItems, chatMoreItem, type ChatBarCalls } from "@/shared/hooks/ChatBarItems";
import { useMuted } from "@/shared/lib/message_notices";
import { spaceChatFindKey, useChatFindStore } from "@/features/chat-find";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useScopedChatPanel } from "@/features/spaces/chat/chat_side_panel_store";
import { useChatSidebarPreferences } from "@/features/spaces/chat/sidebar/chat_sidebar_preferences";

export type ChatBarMute = ReturnType<typeof useMuted>;

export function chatThreadsItem(props: {
  unread: number;
  open: boolean;
  toggle(): void;
}): ActionBarItem {
  const label = props.unread > 0 ? `Threads, ${props.unread} unread` : "Threads";
  return {
    id: "threads",
    icon: MessagesSquare,
    label,
    priority: 9,
    pressed: props.open,
    onSelect: props.toggle,
    render: () => (
      <span className="relative inline-flex">
        <IconButton label={label} variant="quiet" aria-pressed={props.open} onClick={props.toggle}>
          <MessagesSquare />
        </IconButton>
        {props.unread > 0 ? <IndicatorDot /> : null}
      </span>
    ),
  };
}

export function chatMuteItem(mute: ChatBarMute): ActionBarItem {
  return {
    id: "mute",
    icon: mute.muted ? BellOff : Bell,
    label: mute.bySpace
      ? "Muted with the Space"
      : mute.muted
        ? "Unmute notifications"
        : "Mute notifications",
    priority: 2,
    disabled: mute.bySpace,
    onSelect: mute.toggle,
  };
}

export function chatPinnedItem(props: { open: boolean; toggle(): void }): ActionBarItem {
  return {
    id: "pinned",
    icon: Pin,
    label: "Pinned",
    priority: 3,
    pressed: props.open,
    onSelect: props.toggle,
  };
}

export function chatMembersItem(props: {
  open: boolean;
  toggle(): void;
  label?: string;
  icon?: LucideIcon;
}): ActionBarItem {
  return {
    id: "side",
    icon: props.icon ?? Users,
    label: props.label ?? "Members",
    priority: 5,
    pressed: props.open,
    onSelect: props.toggle,
  };
}

export function chatBarActions(parts: {
  calls?: ChatBarCalls;
  threads?: ActionBarItem;
  mute: ActionBarItem;
  pinned: ActionBarItem;
  members?: ActionBarItem;
  extra?: ActionBarItem[];
  more?: ReactNode;
}): ActionBarItem[] {
  return [
    ...chatCallItems(parts.calls),
    ...(parts.threads ? [parts.threads] : []),
    parts.mute,
    parts.pinned,
    ...(parts.members ? [parts.members] : []),
    ...(parts.extra ?? []),
    ...chatMoreItem(parts.more),
  ];
}

export function ChatSearchBox(props: { findKey: string }) {
  const open = useChatFindStore((state) => state.key === props.findKey);
  return (
    <IconButton
      label="Search messages"
      variant="quiet"
      aria-pressed={open}
      onClick={() => {
        const find = useChatFindStore.getState();
        if (open) find.close();
        else find.open(props.findKey);
      }}
    >
      <TextSearch />
    </IconButton>
  );
}

export function useChatBar(props: {
  spaceId: string;
  conversationId?: string;
  muteId: string;
  calls?: ChatBarCalls;
  threads?: { unread: number; open: boolean; toggle(): void };
  side?: { label: string; icon: LucideIcon };
  more?: ReactNode;
}) {
  const { spaceId, conversationId = "", muteId } = props;
  const personal = useSpacesStore(
    (state) => state.spaces.find((space) => space.id === spaceId)?.is_personal,
  );
  const panel = useScopedChatPanel((state) => state);
  const threadOpen = Boolean(panel.threadRootId);
  const { pinnedOpen } = panel;
  const membersShown = !useChatSidebarPreferences((state) => state.value.hideMembers);
  const saveMembers = useChatSidebarPreferences((state) => state.set);
  const mute = useMuted(spaceId, muteId, "this chat");

  const togglePinned = () => {
    if (panel.pinnedOpen) panel.closePinned();
    else panel.openPinned();
  };
  const sidePressed = membersShown && !threadOpen && !pinnedOpen;
  const toggleSide = () => {
    panel.reset();
    saveMembers((current) => ({ ...current, hideMembers: sidePressed }));
  };

  const actions = chatBarActions({
    calls: props.calls,
    threads: props.threads ? chatThreadsItem(props.threads) : undefined,
    mute: chatMuteItem(mute),
    pinned: chatPinnedItem({ open: pinnedOpen, toggle: togglePinned }),
    members: personal
      ? undefined
      : chatMembersItem({
          open: sidePressed,
          toggle: toggleSide,
          label: props.side?.label,
          icon: props.side?.icon,
        }),
    more: props.more,
  });

  const search = <ChatSearchBox findKey={spaceChatFindKey(spaceId, conversationId)} />;

  return { actions, search };
}
