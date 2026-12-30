import { Inbox } from "lucide-react";
import { useMemo, useState, type RefObject } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useShallow } from "zustand/react/shallow";
import { IconButton, Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from "@misty/ui";
import { useNotificationCenter } from "@/features/notifications";
import { useBotsStore, useSessionRegistry } from "@/features/sessions";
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
import { inboxCount, type InboxUpdateNotice, type LiveInboxItem } from "./inbox_items";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import {
  buildThreadPath,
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
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope);
  const folderById = useMemo(() => new Map(repos.map((repo) => [repo.id, repo.name])), [repos]);
  const botsById = useBotsStore((state) => state.botsById);
  const botWaiting = useBotChats((state) => state.waiting);
  const workflowsWaiting = useWorkflowsWaiting();
  const history = useNotificationCenter((state) => state.value.items);

  const threadStands = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, "waiting" | "failed"> = {};
      for (const thread of threads) {
        const session = state.sessions[thread.id];
        if (!session) continue;
        if (sessionNeedsApproval(session)) next[thread.id] = "waiting";
        else if (!session.activeRunId && session.runs.at(-1)?.status === "failed")
          next[thread.id] = "failed";
      }
      return next;
    }),
  );

  const registryWaiting = useSessionRegistry(
    useShallow((state) => {
      const next: Record<string, boolean> = {};
      for (const thread of threads) {
        if (state.sessionsById[thread.id]?.status === "needs_you") next[thread.id] = true;
      }
      return next;
    }),
  );

  const live = useMemo<LiveInboxItem[]>(() => {
    const entries: LiveInboxItem[] = [];
    for (const thread of threads) {
      const stands = threadStands[thread.id];
      // One that stopped has a saved notice, which the person can read and remove.
      if (stands === "failed" || (!stands && !registryWaiting[thread.id])) continue;
      entries.push({
        id: `live-thread:${thread.id}`,
        severity: "needs_action",
        title: thread.title,
        detail: folderById.get(thread.folderId) ?? "Build",
        route: buildThreadPath(thread.id),
        engine: thread.engine,
        botState: "needs_you",
      });
    }
    const now = Date.now();
    for (const item of botWaiting) {
      if (item.kind === "finished") continue;
      if (
        item.question &&
        (item.question.state !== "pending" || Date.parse(item.question.expires_at) <= now)
      ) {
        continue;
      }
      const bot = botsById[item.bot_id];
      const severity = item.kind === "failed" ? "failure" : "needs_action";
      if (bot) {
        entries.push({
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
        entries.push({
          id: `live-waiting:${item.id}`,
          severity,
          title: item.title || "Your agent needs you",
          detail: "Build",
          route: botsPath({ waiting: item.id }),
          botState: "needs_you",
        });
      }
    }
    entries.push(...workflowsWaiting);
    return entries;
  }, [botWaiting, botsById, folderById, registryWaiting, threads, threadStands, workflowsWaiting]);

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
  return { live, updateNotice, count: unread + (updateNotice ? 1 : 0) };
}

/** Controlled Inbox popover anchored to a virtual element (the Inbox rail item, or More when unpinned). */
export function InboxPopoverHost({
  open,
  onOpenChange,
  side,
  anchorRef,
  live,
  updateNotice,
}: {
  open: boolean;
  onOpenChange(open: boolean): void;
  side: "left" | "right";
  anchorRef: RefObject<{ getBoundingClientRect(): DOMRect }>;
  live: LiveInboxItem[];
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

/** The Inbox's button in the navbar, the only one there is. It counts what is unread, and Misty's own update. */
export function InboxButton({ side }: { side: "left" | "right" }) {
  const [open, setOpen] = useState(false);
  const { live, updateNotice, count } = useInboxState();
  const inward = side === "left" ? "right" : "left";

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <IconButton label="Inbox" tooltipSide={inward} count={count}>
          <Inbox />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        side={inward}
        size="xl"
        kind="flush"
        aria-label="Inbox"
        data-misty-layer-portal
      >
        <InboxPopover
          live={live}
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
