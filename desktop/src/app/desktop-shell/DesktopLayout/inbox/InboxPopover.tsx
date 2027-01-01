import {
  Bell,
  Check,
  CheckCheck,
  CircleCheck,
  Download,
  Ellipsis,
  RotateCw,
  Settings,
  Trash2,
  Users,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  AgentLogo,
  BotIcon,
  ChoiceGroup,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  IconButton,
  ListRow,
  MenuItem,
  MenuTrigger,
  SearchField,
  SectionHeading,
  StateMark,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  markAllRead,
  markRead,
  removeNotifications,
  useNotificationCenter,
  type NotificationItem,
} from "@features/settings/notifications";
import { useBotsStore } from "@features/agents/sessions";
import { ChatAvatar, spaceReadEvent, spacesAPI } from "@features/spaces";
import type { SavedMessage, UnreadChannelSummary } from "@misty/live/spaces/dueJobsApi";
import {
  inboxGroups,
  type InboxUpdateNotice,
  type LiveInboxActivityItem,
  type LiveInboxItem,
} from "@features/settings/notifications/inboxItems";
import { InboxLaterList, InboxUnreadList } from "./InboxSocialLists";

const removeWithUndo = (ids: readonly string[], message: string) => {
  const undo = removeNotifications(ids);
  notify({ message, action: { label: "Undo", onSelect: undo } });
};

/** Who or what it is from: the person, the Bot, the agent's logo, or an icon for the rest. */
function SenderMark({ item }: { item: NotificationItem }) {
  const avatar = useBotsStore((state) =>
    item.botId ? state.botsById[item.botId]?.avatar : undefined,
  );
  if (item.botId)
    return <BotIcon seed={item.botId} variant={avatar ?? undefined} animated={false} />;
  if (item.engine) return <AgentLogo agent={item.engine} />;
  if (item.actorName) return <ChatAvatar id={item.actorName} name={item.actorName} size="xs" />;
  if (item.source === "shared_workspace") return <Users />;
  return item.source === "task" ? <CircleCheck /> : <Bell />;
}

/** One column for every sender, so all the titles start on the same line. */
const mark = (sender: ReactNode) => (
  <span className="flex size-6 shrink-0 items-center justify-center [&>svg.lucide]:size-(--ui-icon)">
    {sender}
  </span>
);

type InboxTab = "all" | "needs_you" | "unread" | "later" | "working" | "done";

const emptyTitle: Record<InboxTab, string> = {
  all: "You're all caught up",
  needs_you: "Nothing waiting for you",
  unread: "All channels are read",
  later: "Nothing saved for later",
  working: "No agents working",
  done: "No finished runs or updates",
};

/**
 * Everything Misty has to say, organized into four tabs: All, Needs you, Working, and Done.
 * The search at the top narrows the visible items, and Enter opens the first row.
 */
export function InboxPopover({
  live,
  working = [],
  done = [],
  updateNotice,
  onSelectRoute,
  onOpenSettings,
  onClose,
}: {
  live: readonly LiveInboxItem[];
  working?: readonly LiveInboxActivityItem[];
  done?: readonly LiveInboxActivityItem[];
  updateNotice?: InboxUpdateNotice;
  onSelectRoute(route: string): void;
  onOpenSettings(): void;
  onClose(): void;
}) {
  const [tab, setTab] = useState<InboxTab>("all");
  const [search, setSearch] = useState("");
  const [unreadList, setUnreadList] = useState<UnreadChannelSummary[]>([]);
  const [savedList, setSavedList] = useState<SavedMessage[]>([]);
  const [loadingExtra, setLoadingExtra] = useState(false);

  const loadCatchUp = useCallback(async () => {
    setLoadingExtra(true);
    try {
      const [u, s] = await Promise.all([
        spacesAPI.unreadChannels().catch(() => [] as UnreadChannelSummary[]),
        spacesAPI.savedMessages().catch(() => [] as SavedMessage[]),
      ]);
      setUnreadList(u);
      setSavedList(s);
    } finally {
      setLoadingExtra(false);
    }
  }, []);

  useEffect(() => {
    void loadCatchUp();
    const onRefresh = () => void loadCatchUp();
    window.addEventListener(spaceReadEvent, onRefresh);
    window.addEventListener("misty:space-message-event", onRefresh);
    return () => {
      window.removeEventListener(spaceReadEvent, onRefresh);
      window.removeEventListener("misty:space-message-event", onRefresh);
    };
  }, [loadCatchUp]);

  const filteredUnread = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return unreadList;
    return unreadList.filter(
      (item) =>
        item.title.toLowerCase().includes(q) ||
        item.space_name.toLowerCase().includes(q) ||
        (item.latest_preview ?? "").toLowerCase().includes(q),
    );
  }, [unreadList, search]);

  const filteredSaved = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return savedList;
    return savedList.filter(
      (item) =>
        item.preview.toLowerCase().includes(q) ||
        item.sender_name.toLowerCase().includes(q) ||
        item.channel_name.toLowerCase().includes(q) ||
        item.space_name.toLowerCase().includes(q),
    );
  }, [savedList, search]);

  const history = useNotificationCenter((state) => state.value.items);
  const allGroups = useMemo(
    () => inboxGroups(history, live, "", working, done),
    [done, history, live, working],
  );
  const {
    waiting,
    needsYou,
    working: activeWorking,
    done: recentDone,
    updates,
  } = useMemo(
    () => inboxGroups(history, live, search, working, done),
    [done, history, live, search, working],
  );
  const searching = search.trim() !== "";
  const pinned = searching || tab !== "all" ? undefined : updateNotice;
  const hasAny =
    history.length > 0 ||
    live.length > 0 ||
    working.length > 0 ||
    done.length > 0 ||
    unreadList.length > 0 ||
    savedList.length > 0;

  const needsYouTotal = allGroups.waiting.length + allGroups.needsYou.length;
  const workingTotal = allGroups.working.length;
  const doneTotal = allGroups.done.length + allGroups.updates.length;

  const showNeedsYou = tab === "all" || tab === "needs_you";
  const showUnread = tab === "unread";
  const showLater = tab === "later";
  const showWorking = tab === "all" || tab === "working";
  const showDone = tab === "all" || tab === "done";

  const visibleNeedsYou = showNeedsYou ? waiting.length + needsYou.length : 0;
  const visibleWorking = showWorking ? activeWorking.length : 0;
  const visibleDone = showDone ? recentDone.length + updates.length : 0;
  const visibleEmpty =
    !pinned &&
    !visibleNeedsYou &&
    !visibleWorking &&
    !visibleDone &&
    (!showUnread || filteredUnread.length === 0) &&
    (!showLater || filteredSaved.length === 0);

  const openRoute = (route: string) => {
    onClose();
    onSelectRoute(route);
  };
  const openSaved = (item: NotificationItem) => {
    markRead(item.id);
    if (item.route) openRoute(item.route);
  };
  const openFirst = () => {
    if (showNeedsYou && waiting[0]) openRoute(waiting[0].route);
    else if (showNeedsYou && needsYou[0]) openSaved(needsYou[0]);
    else if (showWorking && activeWorking[0]) openRoute(activeWorking[0].route);
    else if (showDone && recentDone[0]) openRoute(recentDone[0].route);
    else if (showDone && updates[0]) openSaved(updates[0]);
  };

  const liveActivityRow = (item: LiveInboxActivityItem, stateKind: "working" | "done") => (
    <ListRow
      key={item.id}
      leading={mark(
        item.botId ? (
          <BotIcon
            state={item.botState ?? (stateKind === "working" ? "working" : "idle")}
            seed={item.botId}
            variant={item.avatar ?? undefined}
          />
        ) : item.engine ? (
          <AgentLogo agent={item.engine} />
        ) : (
          <Bell />
        ),
      )}
      label={item.title}
      description={item.detail}
      state={{ kind: stateKind }}
      onOpen={() => openRoute(item.route)}
    />
  );

  const savedRow = (item: NotificationItem) => (
    <ListRow
      key={item.id}
      leading={mark(<SenderMark item={item} />)}
      label={item.title}
      description={item.body ?? item.hostName}
      badge={item.read ? undefined : <StateMark kind="unread" />}
      state={{ kind: "time", at: item.createdAt }}
      onOpen={() => openSaved(item)}
      menu={
        <>
          {item.read ? null : (
            <MenuItem icon={Check} label="Mark as read" onSelect={() => markRead(item.id)} />
          )}
          <MenuItem
            icon={Trash2}
            label="Remove"
            onSelect={() => removeWithUndo([item.id], "Removed from your inbox")}
          />
        </>
      }
    />
  );

  return (
    <div className="flex h-112 min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-1 pt-2 pr-2 pl-4">
        <Text size="page" weight="semibold" tone="bright" className="min-w-0 flex-1">
          Inbox
        </Text>
        <IconButton
          label="Mark all as read"
          disabled={history.every((item) => item.read)}
          onClick={markAllRead}
        >
          <CheckCheck />
        </IconButton>
        <DropdownMenu>
          <MenuTrigger iconOnly icon={Ellipsis} label="More" />
          <DropdownMenuContent align="end">
            <MenuItem
              icon={Settings}
              label="Notification settings"
              onSelect={() => {
                onClose();
                onOpenSettings();
              }}
            />
            <MenuItem
              icon={Trash2}
              label="Clear inbox"
              disabled={!history.length}
              onSelect={() =>
                removeWithUndo(
                  history.map((item) => item.id),
                  "Inbox cleared",
                )
              }
            />
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      <ChoiceGroup
        label="Inbox categories"
        track="tabs"
        size="sm"
        value={tab}
        onChange={setTab}
        className="mt-2"
        options={[
          { value: "all", label: "All" },
          {
            value: "needs_you",
            label: needsYouTotal ? `Needs you ${needsYouTotal}` : "Needs you",
          },
          {
            value: "unread",
            label: unreadList.length ? `Unread ${unreadList.length}` : "Unread",
          },
          {
            value: "later",
            label: savedList.length ? `Later ${savedList.length}` : "Later",
          },
          {
            value: "working",
            label: workingTotal ? `Working ${workingTotal}` : "Working",
          },
          {
            value: "done",
            label: doneTotal ? `Done ${doneTotal}` : "Done",
          },
        ]}
      />

      {hasAny ? (
        <div className="shrink-0 px-2 pt-2">
          <SearchField
            wide
            autoFocus
            aria-label="Search inbox"
            placeholder="Search inbox"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            onKeyDown={(event) => {
              if (event.key !== "Enter" || event.nativeEvent.isComposing || !searching) return;
              event.preventDefault();
              openFirst();
            }}
          />
        </div>
      ) : null}

      <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto p-2">
        {pinned ? (
          <ListRow
            leading={mark(pinned.retryOnly ? <RotateCw /> : <Download />)}
            label={pinned.retryOnly ? "Retry update check" : pinned.label}
            description={
              pinned.progress != null
                ? `${pinned.progress}% done`
                : pinned.version
                  ? `Misty ${pinned.version}`
                  : undefined
            }
            onOpen={() => {
              onClose();
              pinned.onActivate();
            }}
          />
        ) : null}

        {visibleNeedsYou > 0 ? (
          <>
            {tab === "all" ? <SectionHeading title="Needs you" count={visibleNeedsYou} /> : null}
            {waiting.map((item) => (
              <ListRow
                key={item.id}
                leading={mark(
                  item.botId ? (
                    <BotIcon
                      state={item.botState ?? "needs_you"}
                      seed={item.botId}
                      variant={item.avatar ?? undefined}
                    />
                  ) : item.engine ? (
                    <AgentLogo agent={item.engine} />
                  ) : (
                    <Bell />
                  ),
                )}
                label={item.title}
                description={item.detail}
                state={{ kind: item.severity === "failure" ? "failed" : "waiting" }}
                onOpen={() => openRoute(item.route)}
              />
            ))}
            {needsYou.map(savedRow)}
          </>
        ) : null}

        {visibleWorking > 0 ? (
          <>
            {tab === "all" ? <SectionHeading title="Working" count={visibleWorking} /> : null}
            {activeWorking.map((item) => liveActivityRow(item, "working"))}
          </>
        ) : null}

        {visibleDone > 0 ? (
          <>
            {tab === "all" ? <SectionHeading title="Done" count={visibleDone} /> : null}
            {recentDone.map((item) => liveActivityRow(item, "done"))}
            {updates.map(savedRow)}
          </>
        ) : null}

        {showUnread ? (
          <InboxUnreadList
            loading={loadingExtra}
            items={filteredUnread}
            mark={mark}
            openRoute={openRoute}
            onMarkedRead={(sid, cid) =>
              setUnreadList((current) =>
                current.filter(
                  (row) => !(row.space_id === sid && (row.conversation_id ?? "") === cid),
                ),
              )
            }
          />
        ) : null}

        {showLater ? (
          <InboxLaterList
            loading={loadingExtra}
            items={filteredSaved}
            mark={mark}
            openRoute={openRoute}
            onRemoved={(messageId) =>
              setSavedList((current) => current.filter((row) => row.message_id !== messageId))
            }
            onReload={() => void loadCatchUp()}
          />
        ) : null}

        {visibleEmpty ? (
          <EmptyState inline title={searching ? "Nothing matches" : emptyTitle[tab]} />
        ) : null}
      </div>
    </div>
  );
}
