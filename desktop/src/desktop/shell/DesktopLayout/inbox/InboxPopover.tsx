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
import { useMemo, useState, type ReactNode } from "react";
import {
  AgentLogo,
  BotIcon,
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
} from "@misty/ui";
import {
  markAllRead,
  markRead,
  removeNotifications,
  useNotificationCenter,
  type NotificationItem,
} from "@/features/notifications";
import { useBotsStore } from "@/features/sessions";
import { ChatAvatar } from "@/features/spaces";
import { inboxGroups, type InboxUpdateNotice, type LiveInboxItem } from "./inbox_items";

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

/**
 * Everything Misty has to say, in one list with two groups: what needs the person, and the rest. There are no
 * filters. The search at the top narrows both groups, and Enter opens the first row.
 */
export function InboxPopover({
  live,
  updateNotice,
  onSelectRoute,
  onOpenSettings,
  onClose,
}: {
  live: readonly LiveInboxItem[];
  updateNotice?: InboxUpdateNotice;
  onSelectRoute(route: string): void;
  onOpenSettings(): void;
  onClose(): void;
}) {
  const [search, setSearch] = useState("");
  const history = useNotificationCenter((state) => state.value.items);
  const { waiting, needsYou, updates } = useMemo(
    () => inboxGroups(history, live, search),
    [history, live, search],
  );
  const searching = search.trim() !== "";
  const pinned = searching ? undefined : updateNotice;
  const empty = !history.length && !live.length;

  const openRoute = (route: string) => {
    onClose();
    onSelectRoute(route);
  };
  const openSaved = (item: NotificationItem) => {
    markRead(item.id);
    if (item.route) openRoute(item.route);
  };
  const openFirst = () => {
    const saved = needsYou[0] ?? updates[0];
    if (waiting[0]) openRoute(waiting[0].route);
    else if (saved) openSaved(saved);
  };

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
    <div className={empty ? "flex min-h-0 flex-col" : "flex h-112 min-h-0 flex-col"}>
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

      {empty ? null : (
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
      )}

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

        {waiting.length + needsYou.length > 0 ? (
          <>
            <SectionHeading title="Needs you" count={waiting.length + needsYou.length} />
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

        {updates.length ? (
          <>
            <SectionHeading title="Updates" />
            {updates.map(savedRow)}
          </>
        ) : null}

        {!pinned && !waiting.length && !needsYou.length && !updates.length ? (
          <EmptyState inline title={searching ? "Nothing matches" : "You're all caught up"} />
        ) : null}
      </div>
    </div>
  );
}
