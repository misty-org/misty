import { Inbox } from "lucide-react";
import { useMemo, type RefObject } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { create } from "zustand";
import { useShallow } from "zustand/react/shallow";
import {
  IconButton,
  IndicatorDot,
  Popover,
  PopoverAnchor,
  PopoverContent,
  PopoverTrigger,
} from "@misty/ui";
import { hasNews } from "@misty/work/bots/bot_conversations";
import { activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { useNotificationCenter } from "@/features/notifications";
import { useBotsStore, useSessionRegistry, type UnifiedSessionStatus } from "@/features/sessions";
import { openSettingsEvent } from "@/features/settings";
import {
  useSelfUpdate,
  selfUpdatePercent,
  checkSelfUpdate,
  isNoReleaseError,
} from "@/features/updater";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { routes } from "@/shell/routes";
import { botsPath, useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import { useWorkflowsWaiting } from "@/desktop/shell/DesktopLayout/workflows/workflows_waiting";
import { InboxPopover } from "./InboxPopover";
import {
  inboxCount,
  type InboxUpdateNotice,
  type LiveInboxActivityItem,
  type LiveInboxItem,
} from "./inbox_items";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import {
  buildThreadPath,
  buildThreadRouteId,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import {
  sessionNeedsApproval,
  useWorkspaceStructuredSessionStore,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";

export function useInboxState() {
  const update = useSelfUpdate();
  const navigate = useNavigate();
  const here = useLocation();
  const { account, profile, windowId } = useNavigationOwner();
  const scope =
    account && profile && windowId ? globalScopeKey(account, profile, windowId) : undefined;
  const currentRoute = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route);
  const activeThreadId = buildThreadRouteId(currentRoute);
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope);
  const folderById = useMemo(() => new Map(repos.map((repo) => [repo.id, repo.name])), [repos]);
  const botsById = useBotsStore((state) => state.botsById);
  const botChats = useBotChats((state) => state.chats);
  const botWaiting = useBotChats((state) => state.waiting);
  const workflowsWaiting = useWorkflowsWaiting();
  const history = useNotificationCenter((state) => state.value.items);

  const threadStands = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, "waiting" | "working" | "done" | "failed"> = {};
      for (const thread of threads) {
        const session = state.sessions[thread.id];
        if (!session) continue;
        if (session.activeRunId) {
          next[thread.id] = sessionNeedsApproval(session) ? "waiting" : "working";
          continue;
        }
        const lastRun = session.runs.at(-1);
        if (lastRun?.status === "failed") next[thread.id] = "failed";
        else if (lastRun?.status === "completed" && thread.id !== activeThreadId)
          next[thread.id] = "done";
      }
      return next;
    }),
  );

  const registryStatus = useSessionRegistry(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const thread of threads) {
        const status = state.sessionsById[thread.id]?.status;
        if (status && status !== "idle") next[thread.id] = status;
      }
      return next;
    }),
  );

  const { live, working, done } = useMemo(() => {
    const needsYouEntries: LiveInboxItem[] = [];
    const workingEntries: LiveInboxActivityItem[] = [];
    const doneEntries: LiveInboxActivityItem[] = [];

    for (const thread of threads) {
      const stands = threadStands[thread.id];
      const reg = registryStatus[thread.id];
      const detail = folderById.get(thread.folderId) ?? "Build";
      const route = buildThreadPath(thread.id);
      // One that stopped has a saved notice, which the person can read and remove.
      if (stands === "failed") continue;
      if (stands === "waiting" || (!stands && reg === "needs_you")) {
        needsYouEntries.push({
          id: `live-thread:${thread.id}`,
          severity: "needs_action",
          title: thread.title,
          detail,
          route,
          engine: thread.engine,
          botState: "needs_you",
        });
      } else if (stands === "working" || (!stands && reg === "working")) {
        workingEntries.push({
          id: `working-thread:${thread.id}`,
          title: thread.title,
          detail,
          route,
          engine: thread.engine,
          botState: "working",
        });
      } else if (stands === "done" || (!stands && reg === "done" && thread.id !== activeThreadId)) {
        doneEntries.push({
          id: `done-thread:${thread.id}`,
          title: thread.title,
          detail,
          route,
          engine: thread.engine,
          botState: "idle",
        });
      }
    }

    const now = Date.now();
    const seenBotChats = new Set<string>();
    for (const item of botWaiting) {
      const bot = botsById[item.bot_id];
      if (item.kind === "finished") {
        if (bot && !seenBotChats.has(item.conversation_id)) {
          seenBotChats.add(item.conversation_id);
          doneEntries.push({
            id: `done-bot:${item.conversation_id}`,
            title: bot.name,
            detail: bot.deviceName || "Bot",
            route: botsPath({ bot: bot.botId, chat: item.conversation_id }),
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
      const severity = item.kind === "failed" ? "failure" : "needs_action";
      if (bot) {
        seenBotChats.add(item.conversation_id);
        needsYouEntries.push({
          id: `live-bot:${item.id}`,
          severity,
          title: item.title ? `${bot.name}: ${item.title}` : bot.name,
          detail: bot.deviceName || "Bot",
          route: botsPath({ bot: bot.botId, chat: item.conversation_id }),
          botId: bot.botId,
          avatar: bot.avatar,
          botState: "needs_you",
        });
      } else if (item.question) {
        needsYouEntries.push({
          id: `live-waiting:${item.id}`,
          severity,
          title: item.title || "Your agent needs you",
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
        workingEntries.push({
          id: `working-bot:${chat.id}`,
          title: bot.name,
          detail: bot.deviceName || "Bot",
          route: botsPath({ bot: bot.botId, chat: chat.id }),
          botId: bot.botId,
          avatar: bot.avatar,
          botState: "working",
        });
      } else if (hasNews(chat)) {
        seenBotChats.add(chat.id);
        doneEntries.push({
          id: `done-bot:${chat.id}`,
          title: bot.name,
          detail: bot.deviceName || "Bot",
          route: botsPath({ bot: bot.botId, chat: chat.id }),
          botId: bot.botId,
          avatar: bot.avatar,
          botState: "idle",
        });
      }
    }

    needsYouEntries.push(...workflowsWaiting);
    return { live: needsYouEntries, working: workingEntries, done: doneEntries };
  }, [
    activeThreadId,
    botChats,
    botWaiting,
    botsById,
    folderById,
    registryStatus,
    threads,
    threadStands,
    workflowsWaiting,
  ]);

  const failure = update.phase === "failed" && !isNoReleaseError(update.error);
  const available = ["available", "downloading", "ready"].includes(update.phase);
  const progress = update.phase === "downloading" ? selfUpdatePercent(update) : null;
  const updateLabel = failure
    ? "Update check failed"
    : update.phase === "ready"
      ? "Update ready"
      : update.phase === "downloading"
        ? "Downloading update"
        : "Update available";

  const updateNotice: InboxUpdateNotice | undefined =
    available || failure
      ? {
          label: updateLabel,
          version: update.version,
          progress,
          retryOnly: Boolean(failure && !update.version),
          onActivate: () => {
            if (failure && !update.version) void checkSelfUpdate();
            else
              navigate(routes.update, {
                state: { from: here.pathname + here.search + here.hash },
              });
          },
        }
      : undefined;

  const unread = useMemo(() => inboxCount(history, live), [history, live]);
  return { live, working, done, updateNotice, count: unread + (updateNotice ? 1 : 0) };
}

/** Controlled Inbox popover anchored to a virtual element (the Inbox rail item, or More when unpinned). */
export function InboxPopoverHost({
  open,
  onOpenChange,
  side,
  anchorRef,
  live,
  working,
  done,
  updateNotice,
}: {
  open: boolean;
  onOpenChange(open: boolean): void;
  side: "left" | "right";
  anchorRef: RefObject<{ getBoundingClientRect(): DOMRect }>;
  live: LiveInboxItem[];
  working?: LiveInboxActivityItem[];
  done?: LiveInboxActivityItem[];
  updateNotice?: InboxUpdateNotice;
}) {
  const inward = side === "left" ? "right" : "left";
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverAnchor virtualRef={anchorRef} />
      <PopoverContent
        align="start"
        side={inward}
        sideOffset={8}
        size="xl"
        kind="flush"
        aria-label="Inbox"
        data-misty-layer-portal
      >
        <InboxPopover
          live={live}
          working={working}
          done={done}
          updateNotice={updateNotice}
          onSelectRoute={(route) => requestOpenRoute(route)}
          onOpenSettings={() =>
            window.dispatchEvent(
              new CustomEvent(openSettingsEvent, { detail: { section: "notifications" } }),
            )
          }
          onClose={() => onOpenChange(false)}
        />
      </PopoverContent>
    </Popover>
  );
}

export const useInboxPopover = create<{ open: boolean; setOpen(open: boolean): void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

/** The Inbox button. Counts unread notifications and Misty's own updates. */
export function InboxButton({
  side,
  placement = "rail",
}: {
  side: "left" | "right";
  placement?: "rail" | "bar";
}) {
  const open = useInboxPopover((state) => state.open);
  const setOpen = useInboxPopover((state) => state.setOpen);
  const { live, working, done, updateNotice, count } = useInboxState();
  const bar = placement === "bar";
  const popoverSide = bar ? "bottom" : side === "left" ? "right" : "left";

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <span className="relative flex">
        <PopoverTrigger asChild>
          <IconButton
            label="Inbox"
            tooltipSide={popoverSide}
            count={count}
            data-misty-window-drag-block={bar ? "true" : undefined}
          >
            <Inbox />
          </IconButton>
        </PopoverTrigger>
        {count === 0 && working.length > 0 ? (
          <IndicatorDot state="working" className="top-0.5 right-0.5" />
        ) : null}
      </span>
      <PopoverContent
        align="end"
        side={popoverSide}
        sideOffset={bar ? 6 : undefined}
        size="xl"
        kind="flush"
        aria-label="Inbox"
        data-misty-layer-portal
      >
        <InboxPopover
          live={live}
          working={working}
          done={done}
          updateNotice={updateNotice}
          onSelectRoute={(route) => requestOpenRoute(route)}
          onOpenSettings={() =>
            window.dispatchEvent(
              new CustomEvent(openSettingsEvent, { detail: { section: "notifications" } }),
            )
          }
          onClose={() => setOpen(false)}
        />
      </PopoverContent>
    </Popover>
  );
}
