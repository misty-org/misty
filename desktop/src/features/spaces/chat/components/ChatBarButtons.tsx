import type { ReactNode } from "react";
import {
  Bell,
  BellOff,
  MessagesSquare,
  Pin,
  Search,
  TextSearch,
  Users,
  type LucideIcon,
} from "lucide-react";
import { IconButton, IndicatorDot, type ActionBarItem } from "@misty-ui/desktop";
import { chatCallItems, chatMoreItem, type ChatBarCalls } from "@shared/hooks/ChatBarItems";
import { useMuted } from "@shared/lib/messageNotices";
import { spaceChatFindKey, useChatFindStore } from "@features/agents/chat-find";
import { useScopedChatPanel } from "@features/spaces/chat/chatSidePanelStore";
import { useChatSidebarPreferences } from "@features/spaces/chat/sidebar/chatSidebarPreferences";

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
  const panel = useScopedChatPanel((state) => state);
  const threadOpen = Boolean(panel.threadRootId) || panel.threadsListOpen;
  const { pinnedOpen, searchOpen, profileUserId } = panel;
  const membersShown = !useChatSidebarPreferences((state) => state.value.hideMembers);
  const saveMembers = useChatSidebarPreferences((state) => state.set);
  const mute = useMuted(spaceId, muteId, "this chat");

  const togglePinned = () => {
    if (panel.pinnedOpen) panel.closePinned();
    else panel.openPinned();
  };
  const toggleSearchPanel = () => {
    if (panel.searchOpen) panel.closeSearch();
    else panel.openSearch("messages");
  };
  const sidePressed = membersShown && !threadOpen && !pinnedOpen && !searchOpen && !profileUserId;
  const toggleSide = () => {
    panel.reset();
    saveMembers((current) => ({ ...current, hideMembers: sidePressed }));
  };

  const actions = chatBarActions({
    calls: props.calls,
    threads: props.threads ? chatThreadsItem(props.threads) : undefined,
    mute: chatMuteItem(mute),
    pinned: chatPinnedItem({ open: pinnedOpen, toggle: togglePinned }),
    members: chatMembersItem({
      open: sidePressed,
      toggle: toggleSide,
      label: props.side?.label,
      icon: props.side?.icon,
    }),
    extra: [
      {
        id: "space-search",
        icon: Search,
        label: "Search & files",
        priority: 4,
        pressed: searchOpen,
        onSelect: toggleSearchPanel,
      },
    ],
    more: props.more,
  });

  const search = <ChatSearchBox findKey={spaceChatFindKey(spaceId, conversationId)} />;

  return { actions, search };
}
