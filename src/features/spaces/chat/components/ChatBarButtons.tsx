import { useState, type ReactNode } from "react";
import { Bell, BellOff, Pin, TextSearch, Users, type LucideIcon } from "lucide-react";
import {
  IconButton,
  Popover,
  PopoverContent,
  PopoverTrigger,
  SearchField,
  type ActionBarItem,
} from "@misty/ui";
import { chatCallItems, chatMoreItem, type ChatBarCalls } from "@/shared/hooks/ChatBarItems";
import { useMuted } from "@/shared/lib/message_notices";
import { useChatSidePanel } from "@/features/spaces/chat/chat_side_panel_store";
import { useChatSidebarPreferences } from "@/features/spaces/chat/sidebar/chat_sidebar_preferences";

export type ChatBarMute = ReturnType<typeof useMuted>;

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
  mute: ActionBarItem;
  pinned: ActionBarItem;
  members: ActionBarItem;
  extra?: ActionBarItem[];
  more?: ReactNode;
}): ActionBarItem[] {
  return [
    ...chatCallItems(parts.calls),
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
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <IconButton
          label="Search messages"
          variant="quiet"
          aria-pressed={open || Boolean(props.value)}
        >
          <TextSearch />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent align="end" size="sm" kind="panel">
        <SearchField
          autoFocus
          aria-label="Search messages"
          placeholder="Find in channel…"
          value={props.value}
          onChange={(event) => props.onChange(event.target.value)}
          onClear={() => {
            props.onClear();
            setOpen(false);
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              props.onSearch(props.value.trim());
            } else if (event.key === "Escape") {
              event.preventDefault();
              setOpen(false);
            }
          }}
        />
      </PopoverContent>
    </Popover>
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
  const { spaceId, muteId } = props;
  const [searchText, setSearchText] = useState("");
  const [searchedText, setSearchedText] = useState("");
  const closeSearch = () => {
    setSearchText("");
    setSearchedText("");
  };

  const threadOpen = useChatSidePanel((panel) => Boolean(panel.threadRootId));
  const pinnedOpen = useChatSidePanel((panel) => panel.pinnedOpen);
  const membersShown = !useChatSidebarPreferences((state) => state.value.hideMembers);
  const saveMembers = useChatSidebarPreferences((state) => state.set);
  const mute = useMuted(spaceId, muteId, "this chat");

  const togglePinned = () => {
    closeSearch();
    const panel = useChatSidePanel.getState();
    if (panel.pinnedOpen) panel.closePinned();
    else panel.openPinned();
  };
  const sidePressed = membersShown && !searchedText && !threadOpen && !pinnedOpen;
  const toggleSide = () => {
    closeSearch();
    useChatSidePanel.getState().reset();
    saveMembers((current) => ({ ...current, hideMembers: sidePressed }));
  };

  const actions = chatBarActions({
    calls: props.calls,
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
