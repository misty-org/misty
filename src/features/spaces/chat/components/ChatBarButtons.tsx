import { useState, type ReactNode } from "react";
import { Bell, BellOff, MessagesSquare, Pin, Users, type LucideIcon } from "lucide-react";
import { IconButton, IndicatorDot, SearchField, type ActionBarItem } from "@misty/ui";
import { chatCallItems, chatMoreItem, type ChatBarCalls } from "@/shared/hooks/ChatBarItems";
import { useMuted } from "@/shared/lib/message_notices";
import { useChatSidePanel } from "@/features/spaces/chat/chat_side_panel_store";
import { useThreadsUnread } from "@/features/spaces/chat/hooks/use_threads_unread";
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
    pressed: mute.muted,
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
  threads: ActionBarItem;
  mute: ActionBarItem;
  pinned: ActionBarItem;
  members: ActionBarItem;
  extra?: ActionBarItem[];
  more?: ReactNode;
}): ActionBarItem[] {
  return [
    ...chatCallItems(parts.calls),
    parts.threads,
    parts.mute,
    parts.pinned,
    parts.members,
    ...(parts.extra ?? []),
    ...chatMoreItem(parts.more),
  ];
}

export function ChatSearchBox(props: {
  value: string;
  onChange(value: string): void;
  onSearch(value: string): void;
  onClear(): void;
}) {
  return (
    <SearchField
      containerClassName="w-56"
      aria-label="Search messages"
      placeholder="Search messages"
      value={props.value}
      onChange={(event) => props.onChange(event.target.value)}
      onClear={props.onClear}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          props.onSearch(props.value.trim());
        }
      }}
    />
  );
}

export function useChatBar(props: {
  spaceId: string;
  conversationId?: string;
  muteId: string;
  calls?: ChatBarCalls;
  side?: { label: string; icon: LucideIcon };
  more?: ReactNode;
}) {
  const { spaceId, conversationId = "", muteId } = props;
  const [searchText, setSearchText] = useState("");
  const [searchedText, setSearchedText] = useState("");
  const closeSearch = () => {
    setSearchText("");
    setSearchedText("");
  };

  const threadsUnread = useThreadsUnread(spaceId, conversationId);
  const threadOpen = useChatSidePanel((panel) => Boolean(panel.threadRootId));
  const threadsListOpen = useChatSidePanel((panel) => panel.threadsListOpen);
  const pinnedOpen = useChatSidePanel((panel) => panel.pinnedOpen);
  const membersShown = !useChatSidebarPreferences((state) => state.value.hideMembers);
  const saveMembers = useChatSidebarPreferences((state) => state.set);
  const mute = useMuted(spaceId, muteId, "this chat");

  const threadsOpen = threadsListOpen || threadOpen;
  const toggleThreads = () => {
    closeSearch();
    const panel = useChatSidePanel.getState();
    if (panel.threadsListOpen || panel.threadRootId) panel.reset();
    else panel.openThreadsList();
  };
  const togglePinned = () => {
    closeSearch();
    const panel = useChatSidePanel.getState();
    if (panel.pinnedOpen) panel.closePinned();
    else panel.openPinned();
  };
  const sidePressed = membersShown && !searchedText && !threadsOpen && !pinnedOpen;
  const toggleSide = () => {
    closeSearch();
    useChatSidePanel.getState().reset();
    saveMembers((current) => ({ ...current, hideMembers: sidePressed }));
  };

  const actions = chatBarActions({
    calls: props.calls,
    threads: chatThreadsItem({ unread: threadsUnread, open: threadsOpen, toggle: toggleThreads }),
    mute: chatMuteItem(mute),
    pinned: chatPinnedItem({ open: pinnedOpen, toggle: togglePinned }),
    members: chatMembersItem({
      open: sidePressed,
      toggle: toggleSide,
      label: props.side?.label,
      icon: props.side?.icon,
    }),
    more: props.more,
  });

  const search = (
    <ChatSearchBox
      value={searchText}
      onChange={(value) => {
        setSearchText(value);
        if (!value) setSearchedText("");
      }}
      onSearch={setSearchedText}
      onClear={closeSearch}
    />
  );

  return { actions, search, searchedText, closeSearch };
}
