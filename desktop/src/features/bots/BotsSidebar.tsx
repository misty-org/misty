import { lazy, Suspense, useMemo, useState } from "react";
import {
  Archive,
  BarChart3,
  Columns2,
  LayoutTemplate,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Plus,
  SquarePlus,
  Users,
} from "lucide-react";
import {
  BotIcon,
  Button,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  Text,
  type BotIconState,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty-ui/desktop";
import { botSummary, type BotConversation } from "@misty/agent-kit/bots/botConversations";
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@app/windows";
import { useBotsStore, type StoredBotRecord } from "@features/agents/sessions";
import {
  openWorkPage,
  openWorkspaceRouteIn,
  openWorkspaceRouteInTab,
  type OpenPlace,
} from "@app/shell/spaceNavigation";
import { archiveBot, cloneBot, removeBot } from "./botCards";
import { botsPath, botsPlace, isBotsRoute, useBotChats } from "./botChats";
import { BotItems, RenameBotDialog } from "./BotItems";
import { useOnceOpen } from "@shared/hooks/useOnceOpen";

const BotWorkersOverviewDialog = lazy(() =>
  import("./BotWorkersPanel").then((module) => ({ default: module.BotWorkersOverviewDialog })),
);
const BotResultsDashboardDialog = lazy(() =>
  import("./BotResultsDashboard").then((module) => ({ default: module.BotResultsDashboardDialog })),
);
const BotTemplatesDialog = lazy(() =>
  import("./BotTemplatesAndAssistant").then((module) => ({ default: module.BotTemplatesDialog })),
);

const faceOf = (state: BotConversation["state"]): BotIconState =>
  state === "waiting" ? "needs_you" : state === "working" ? "working" : "idle";

const dotOf = (state: BotConversation["state"], unread: boolean): WorkbenchRow["statusDot"] =>
  state === "waiting" || state === "failed"
    ? "waiting"
    : state === "working"
      ? "running"
      : unread
        ? "done"
        : "idle";

/**
 * Builds the Bots sidebar section and its dialogs so Build's
 * sidebar can place Bots directly below Projects inside one `WorkSidebarList`.
 */
export function useBotsSidebarSection({
  account,
  onOpen,
}: {
  account: string;
  onOpen(view: WorkspaceView): void;
}) {
  const route = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route);
  const botsById = useBotsStore((state) => state.botsById);
  const chats = useBotChats((state) => state.chats);
  const [renamingBot, setRenamingBot] = useState<StoredBotRecord | null>(null);
  const [showArchived, setShowArchived] = useState(false);
  const [templatesOpen, setTemplatesOpen] = useState(false);
  const [workersOpen, setWorkersOpen] = useState(false);
  const [resultsOpen, setResultsOpen] = useState(false);
  const place = isBotsRoute(route) ? botsPlace(route ?? "") : undefined;
  const go = (open: Parameters<typeof botsPath>[0]) => openWorkPage(botsPath(open), onOpen);
  const split = (bot: string, side: OpenPlace) =>
    openWorkspaceRouteIn(botsPath({ bot }), side, onOpen);

  const archivedCount = useMemo(
    () => Object.values(botsById).filter((bot) => bot.archived).length,
    [botsById],
  );

  const bots = useMemo(
    () =>
      Object.values(botsById)
        .filter((bot) => (showArchived ? Boolean(bot.archived) : !bot.archived))
        .map((bot) => ({ bot, summary: botSummary(chats, bot.botId) }))
        .sort((a, b) =>
          (b.summary.chat?.last_at ?? "").localeCompare(a.summary.chat?.last_at ?? ""),
        ),
    [botsById, chats, showArchived],
  );

  const rows = bots.map<WorkbenchRow>(({ bot, summary }) => {
    return {
      id: bot.botId,
      title: bot.name,
      icon: (
        <BotIcon
          state={faceOf(summary.state)}
          seed={bot.botId}
          variant={bot.avatar || undefined}
          className="size-5"
        />
      ),
      current: place?.bot === bot.botId,
      statusDot: dotOf(summary.state, summary.unread),
      onOpen: () => go({ bot: bot.botId }),
      route: botsPath({ bot: bot.botId }),
      actions: () => (
        <>
          <MenuItem
            icon={SquarePlus}
            label="Open in new tab"
            onSelect={() => openWorkspaceRouteInTab(botsPath({ bot: bot.botId }), onOpen)}
          />
          <MenuSubmenu icon={Columns2} label="Split">
            <MenuItem
              icon={PanelRight}
              label="Split right"
              onSelect={() => split(bot.botId, "right")}
            />
            <MenuItem
              icon={PanelLeft}
              label="Split left"
              onSelect={() => split(bot.botId, "left")}
            />
            <MenuItem
              icon={PanelBottom}
              label="Split down"
              onSelect={() => split(bot.botId, "down")}
            />
            <MenuItem icon={PanelTop} label="Split up" onSelect={() => split(bot.botId, "up")} />
          </MenuSubmenu>
          <MenuSeparator />
          <BotItems
            archived={Boolean(bot.archived)}
            onRename={() => setRenamingBot(bot)}
            onClone={() =>
              void cloneBot(bot).then((copy) => {
                if (copy) go({ bot: copy.botId });
              })
            }
            onArchive={() => void archiveBot(bot, !bot.archived)}
            onDelete={() => void removeBot(bot)}
          />
        </>
      ),
    };
  });

  const section: WorkbenchSection = {
    id: "bots",
    title: showArchived ? `Archived Bots (${archivedCount})` : "Bots",
    rows,
    tools: (
      <>
        <IconButton label="Bot results dashboard" onClick={() => setResultsOpen(true)}>
          <BarChart3 />
        </IconButton>
        <IconButton label="Bots and running workers" onClick={() => setWorkersOpen(true)}>
          <Users />
        </IconButton>
        <IconButton label="Starter templates" onClick={() => setTemplatesOpen(true)}>
          <LayoutTemplate />
        </IconButton>
        {archivedCount > 0 || showArchived ? (
          <IconButton
            label={showArchived ? "Show active Bots" : `Show archived Bots (${archivedCount})`}
            aria-pressed={showArchived}
            onClick={() => setShowArchived((v) => !v)}
          >
            <Archive />
          </IconButton>
        ) : null}
        <IconButton label="New Bot" onClick={() => go({ making: true })}>
          <Plus />
        </IconButton>
      </>
    ),
    empty: (
      <div className="flex flex-col items-start gap-3 px-2 py-2">
        <Text size="meta" tone="muted" wrap>
          A Bot is an agent with a job of its own. It keeps at it on a schedule, even when you’re
          away.
        </Text>
        <Button variant="primary" icon={Plus} onClick={() => go({ making: true })}>
          New Bot
        </Button>
      </div>
    ),
  };

  const templatesLoaded = useOnceOpen(templatesOpen);
  const workersLoaded = useOnceOpen(workersOpen);
  const resultsLoaded = useOnceOpen(resultsOpen);
  const dialogs = (
    <>
      {renamingBot ? (
        <RenameBotDialog bot={renamingBot} onClose={() => setRenamingBot(null)} />
      ) : null}
      <Suspense fallback={null}>
        {templatesLoaded ? (
          <BotTemplatesDialog
            open={templatesOpen}
            account={account}
            onCreated={(created) => go({ bot: created.botId })}
            onClose={() => setTemplatesOpen(false)}
          />
        ) : null}
        {workersLoaded ? (
          <BotWorkersOverviewDialog open={workersOpen} onClose={() => setWorkersOpen(false)} />
        ) : null}
        {resultsLoaded ? (
          <BotResultsDashboardDialog open={resultsOpen} onClose={() => setResultsOpen(false)} />
        ) : null}
      </Suspense>
    </>
  );

  return { section, dialogs };
}
