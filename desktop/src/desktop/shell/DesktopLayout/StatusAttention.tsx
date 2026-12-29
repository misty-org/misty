import { AlertCircle, Download, RotateCw } from "lucide-react";
import { useContext, useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useShallow } from "zustand/react/shallow";
import {
  AgentLogo,
  BotIcon,
  Button,
  NavList,
  NavRow,
  NavRowLabel,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
  cn,
  type BotIconState,
} from "@misty/ui";
import { hasNews } from "@misty/work/bots/bot_conversations";
import { activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { useBotsStore, useSessionRegistry, type UnifiedSessionStatus } from "@/features/sessions";
import {
  useSelfUpdate,
  selfUpdatePercent,
  checkSelfUpdate,
  isNoReleaseError,
} from "@/features/updater";
import { routes } from "@/shell/routes";
import { botsPath, useBotChats } from "./bots/bot_chats";
import { AgentDashboardContext, useBottomBarOpen } from "./bottom_bar_open_context";
import { globalScopeKey, useNavigationOwner } from "./shell_modes";
import { revealDestination } from "./use_shell_navigation";
import { buildThreadPath, buildThreadRouteId, useBuildThreads } from "./workbench/build_threads";
import { useRepositoryRegistry } from "./workbench/repository_registry";
import { useWorkspaceStructuredSessionStore } from "./workbench/workspaces/workspace_structured_session_store";

type ActivityBucketKey = "needs_you" | "working" | "done" | "idle";

interface ActivityEntry {
  id: string;
  title: string;
  detail: string;
  route: string;
  engine?: string;
  isBot?: boolean;
  botId?: string;
  avatar?: string | null;
  botState?: BotIconState;
}

const BUCKETS: readonly {
  key: ActivityBucketKey;
  label: string;
  emptyLabel: string;
  dotClass: string;
  textClass: string;
}[] = [
  {
    key: "needs_you",
    label: "Needs you",
    emptyLabel: "Nothing waiting for you",
    dotClass: "bg-tone-red",
    textClass: "text-tone-red",
  },
  {
    key: "working",
    label: "Working",
    emptyLabel: "No agents working",
    dotClass: "bg-tone-amber",
    textClass: "text-tone-amber",
  },
  {
    key: "done",
    label: "Done",
    emptyLabel: "No finished runs",
    dotClass: "bg-tone-blue",
    textClass: "text-tone-blue",
  },
  {
    key: "idle",
    label: "Idle",
    emptyLabel: "No idle threads",
    dotClass: "bg-cream-muted/60",
    textClass: "text-cream-muted",
  },
];

function ActivityBucketButton({
  bucket,
  entries,
  currentRoute,
  onSelect,
}: {
  bucket: (typeof BUCKETS)[number];
  entries: readonly ActivityEntry[];
  currentRoute: string | undefined;
  onSelect(route: string): void;
}) {
  const [open, setOpen] = useState(false);
  const count = entries.length;
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="quiet"
          size="sm"
          aria-label={`${bucket.label}: ${count}`}
          className={cn(
            "gap-1.5 px-2 text-caption font-medium tabular-nums",
            count === 0 && "opacity-70 hover:opacity-100 data-[state=open]:opacity-100",
          )}
        >
          <span
            aria-hidden="true"
            className={cn("size-1.5 shrink-0 rounded-full", bucket.dotClass)}
          />
          <span className={bucket.key === "idle" ? undefined : bucket.textClass}>
            {bucket.label}
          </span>
          <span className={cn("opacity-85", bucket.key === "idle" ? undefined : bucket.textClass)}>
            {count}
          </span>
        </Button>
      </PopoverTrigger>
      <PopoverContent align="center" side="top" size="md" kind="list" data-misty-layer-portal>
        <div className="flex max-h-80 flex-col gap-1 overflow-y-auto">
          <div className="flex items-center gap-1.5 px-2 py-1">
            <span
              aria-hidden="true"
              className={cn("size-1.5 shrink-0 rounded-full", bucket.dotClass)}
            />
            <Text size="control" weight="semibold" className={bucket.textClass}>
              {bucket.label}
            </Text>
            <Text size="meta" tone="muted" className="ml-auto tabular-nums">
              {count}
            </Text>
          </div>
          {count === 0 ? (
            <Text size="meta" tone="muted" className="px-2 py-2">
              {bucket.emptyLabel}
            </Text>
          ) : (
            <NavList>
              {entries.map((entry) => {
                const current = currentRoute === entry.route;
                return (
                  <NavRow
                    key={entry.id}
                    hover="fill"
                    current={current}
                    onClick={() => {
                      setOpen(false);
                      onSelect(entry.route);
                    }}
                  >
                    {entry.isBot ? (
                      <BotIcon
                        state={entry.botState ?? "idle"}
                        seed={entry.botId ?? entry.id}
                        variant={entry.avatar ?? undefined}
                        className="size-4 shrink-0"
                      />
                    ) : entry.engine ? (
                      <span className="flex size-4 shrink-0 items-center justify-center">
                        <AgentLogo agent={entry.engine} />
                      </span>
                    ) : (
                      <BotIcon
                        state={entry.botState ?? "idle"}
                        seed={entry.id}
                        className="size-4 shrink-0"
                      />
                    )}
                    <NavRowLabel bright={current} className="min-w-0 flex-1">
                      {entry.title}
                    </NavRowLabel>
                    {entry.detail ? (
                      <Text size="micro" tone="muted" className="max-w-28 shrink-0 truncate">
                        {entry.detail}
                      </Text>
                    ) : null}
                  </NavRow>
                );
              })}
            </NavList>
          )}
        </div>
      </PopoverContent>
    </Popover>
  );
}

export function FlatActivityStrip() {
  const dashboard = useContext(AgentDashboardContext);
  const openView = useBottomBarOpen();
  const { account, profile, windowId } = useNavigationOwner();
  const scope =
    account && profile && windowId ? globalScopeKey(account, profile, windowId) : undefined;
  const currentRoute = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route);
  const activeThreadId = buildThreadRouteId(currentRoute);
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope);
  const folderById = useMemo(() => new Map(repos.map((repo) => [repo.id, repo.name])), [repos]);

  const liveByThread = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, ActivityBucketKey> = {};
      for (const thread of threads) {
        const live = state.sessions[thread.id];
        if (!live) continue;
        if (live.activeRunId) {
          const activeRun = live.runs.find((item) => item.run.id === live.activeRunId);
          const requests =
            activeRun?.events.filter((event) => event.kind === "approval_request").length ?? 0;
          const decisions =
            activeRun?.events.filter((event) => event.kind === "approval_decision").length ?? 0;
          next[thread.id] = requests > decisions ? "needs_you" : "working";
          continue;
        }
        const lastRun = live.runs[live.runs.length - 1];
        if (lastRun?.status === "completed" && thread.id !== activeThreadId) {
          next[thread.id] = "done";
        }
      }
      return next;
    }),
  );

  const registryByThread = useSessionRegistry(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const thread of threads) {
        const status = state.sessionsById[thread.id]?.status;
        if (status && status !== "idle") next[thread.id] = status;
      }
      return next;
    }),
  );

  const botsById = useBotsStore((state) => state.botsById);
  const botChats = useBotChats((state) => state.chats);
  const botWaiting = useBotChats((state) => state.waiting);

  const entriesByBucket = useMemo(() => {
    const groups: Record<ActivityBucketKey, ActivityEntry[]> = {
      needs_you: [],
      working: [],
      done: [],
      idle: [],
    };

    for (const thread of threads) {
      const bucket: ActivityBucketKey =
        liveByThread[thread.id] ?? registryByThread[thread.id] ?? "idle";
      if (!thread.started && bucket === "idle") continue;
      groups[bucket].push({
        id: `thread:${thread.id}`,
        title: thread.title,
        detail: folderById.get(thread.folderId) ?? "Build",
        route: buildThreadPath(thread.id),
        engine: thread.engine,
        botState: bucket === "needs_you" ? "needs_you" : bucket === "working" ? "working" : "idle",
      });
    }

    const now = Date.now();
    const seenBotChats = new Set<string>();
    for (const item of botWaiting) {
      const bot = botsById[item.bot_id];
      if (item.kind === "finished") {
        if (bot && !seenBotChats.has(item.conversation_id)) {
          seenBotChats.add(item.conversation_id);
          groups.done.push({
            id: `bot:${item.conversation_id}`,
            title: bot.name,
            detail: bot.deviceName || "Bot",
            route: botsPath({ bot: bot.botId, chat: item.conversation_id }),
            isBot: true,
            botId: bot.botId,
            avatar: bot.avatar,
            botState: "idle",
          });
        }
        continue;
      }
      if (
        item.question &&
        (item.question.state !== "pending" || Date.parse(item.question.expires_at) <= now)
      ) {
        continue;
      }
      if (bot) {
        seenBotChats.add(item.conversation_id);
        groups.needs_you.push({
          id: `bot:${item.conversation_id}`,
          title: bot.name,
          detail: bot.deviceName || "Bot",
          route: botsPath({ bot: bot.botId, chat: item.conversation_id }),
          isBot: true,
          botId: bot.botId,
          avatar: bot.avatar,
          botState: "needs_you",
        });
      } else if (item.question) {
        groups.needs_you.push({
          id: `waiting:${item.id}`,
          title: item.title || "Your agent",
          detail: "Build",
          route: botsPath({ waiting: item.id }),
          botState: "needs_you",
        });
      }
    }

    for (const chat of botChats) {
      if (chat.archived_at || seenBotChats.has(chat.id)) continue;
      const bot = botsById[chat.bot_id];
      if (!bot) continue;
      if (chat.state === "working") {
        seenBotChats.add(chat.id);
        groups.working.push({
          id: `bot:${chat.id}`,
          title: bot.name,
          detail: bot.deviceName || "Bot",
          route: botsPath({ bot: bot.botId, chat: chat.id }),
          isBot: true,
          botId: bot.botId,
          avatar: bot.avatar,
          botState: "working",
        });
      } else if (hasNews(chat)) {
        seenBotChats.add(chat.id);
        groups.done.push({
          id: `bot:${chat.id}`,
          title: bot.name,
          detail: bot.deviceName || "Bot",
          route: botsPath({ bot: bot.botId, chat: chat.id }),
          isBot: true,
          botId: bot.botId,
          avatar: bot.avatar,
          botState: "idle",
        });
      }
    }

    return groups;
  }, [botChats, botWaiting, botsById, folderById, liveByThread, registryByThread, threads]);

  if (!dashboard) return null;

  return (
    <div
      data-slot="flat-activity-strip"
      className="flex items-center gap-0.5"
      role="group"
      aria-label="Agent activity"
    >
      {BUCKETS.map((bucket) => (
        <ActivityBucketButton
          key={bucket.key}
          bucket={bucket}
          entries={entriesByBucket[bucket.key]}
          currentRoute={currentRoute}
          onSelect={(route) => revealDestination(route, openView)}
        />
      ))}
    </div>
  );
}

export function StatusAttention({ popoverSide = "top" }: { popoverSide?: "top" | "bottom" }) {
  const [open, setOpen] = useState(false);
  const update = useSelfUpdate();
  const navigate = useNavigate();
  const here = useLocation();
  const failure = update.phase === "failed" && !isNoReleaseError(update.error);
  const available = ["available", "downloading", "ready"].includes(update.phase);
  if (!available && !failure) return null;
  const progress = update.phase === "downloading" ? selfUpdatePercent(update) : null;
  const label = failure
    ? "Update check failed"
    : update.phase === "ready"
      ? "Update ready"
      : update.phase === "downloading"
        ? "Downloading update"
        : "Update available";
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="secondary"
          className="tabular-nums"
          icon={failure ? AlertCircle : Download}
          aria-label={label}
        >
          {progress === null ? null : `${progress}%`}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" side={popoverSide} size="md" kind="list">
        <div className="flex max-h-80 flex-col gap-1 overflow-y-auto">
          <Text size="control" weight="semibold" className="px-2 py-1">
            Needs attention
          </Text>
          <NavRow
            onClick={() => {
              setOpen(false);
              if (failure && !update.version) void checkSelfUpdate();
              else
                navigate(routes.update, {
                  state: { from: here.pathname + here.search + here.hash },
                });
            }}
          >
            {failure && !update.version ? <RotateCw /> : <Download />}
            <NavRowLabel className="flex-1">
              {failure && !update.version ? "Retry update check" : label}
            </NavRowLabel>
            {update.version && (
              <Text tone="muted" size="meta">
                {update.version}
              </Text>
            )}
          </NavRow>
        </div>
      </PopoverContent>
    </Popover>
  );
}
