import { useMemo, useState } from "react";
import { Columns2, PanelBottom, PanelLeft, PanelRight, PanelTop, Plus } from "lucide-react";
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
} from "@misty/ui";
import { botSummary, type BotConversation } from "@misty/work/bots/bot_conversations";
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@/features/app-windows";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { WorkSidebarList } from "@/features/work/WorkSidebarList";
import {
  openWorkPage,
  openWorkspaceRouteIn,
  type OpenPlace,
} from "@/desktop/shell/DesktopLayout/space_navigation";
import { nextRunText, useNextRuns } from "./bot_automations";
import { removeBot } from "./bot_cards";
import { botsPath, botsPlace, isBotsRoute, useBotChats } from "./bot_chats";
import { BotItems, RenameBotDialog } from "./BotItems";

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
 * The sidebar of the Bots page. It is Build's, with a row for each Bot. A Bot has one chat, so its
 * row opens it.
 */
export function BotsSidebar({
  account,
  onOpen,
}: {
  account: string;
  onOpen(view: WorkspaceView): void;
}) {
  const route = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route);
  const botsById = useBotsStore((state) => state.botsById);
  const chats = useBotChats((state) => state.chats);
  const nextRuns = useNextRuns(account);
  const [renamingBot, setRenamingBot] = useState<StoredBotRecord | null>(null);
  const place = isBotsRoute(route) ? botsPlace(route ?? "") : undefined;
  const go = (open: Parameters<typeof botsPath>[0]) => openWorkPage(botsPath(open), onOpen);
  const split = (bot: string, side: OpenPlace) =>
    openWorkspaceRouteIn(botsPath({ bot }), side, onOpen);

  const bots = useMemo(
    () =>
      Object.values(botsById)
        .filter((bot) => !bot.archived)
        .map((bot) => ({ bot, summary: botSummary(chats, bot.botId) }))
        .sort((a, b) =>
          (b.summary.chat?.last_at ?? "").localeCompare(a.summary.chat?.last_at ?? ""),
        ),
    [botsById, chats],
  );

  const rows = bots.map<WorkbenchRow>(({ bot, summary }) => {
    const next = nextRuns.get(bot.botId);
    const when = next ? nextRunText(next) : "";
    return {
      id: bot.botId,
      title: bot.name,
      detail: when ? `next ${when}` : undefined,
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
      trailingBadge: when ? (
        <Text as="span" bare size="micro" tone="muted" className="shrink-0">
          {when}
        </Text>
      ) : undefined,
      onOpen: () => go({ bot: bot.botId }),
      actions: () => (
        <>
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
          <BotItems onRename={() => setRenamingBot(bot)} onDelete={() => void removeBot(bot)} />
        </>
      ),
    };
  });

  const section: WorkbenchSection = {
    id: "bots",
    title: "Bots",
    rows,
    tools: (
      <IconButton label="New Bot" onClick={() => go({ making: true })}>
        <Plus />
      </IconButton>
    ),
    empty: (
      <div className="flex flex-col items-start gap-3 px-2 py-2">
        <Text size="meta" tone="muted" wrap>
          A Bot is an agent with a job of its own. It keeps at it on a schedule, even when you’re
          away.
        </Text>
        <Button variant="quiet" icon={Plus} onClick={() => go({ making: true })}>
          New Bot
        </Button>
      </div>
    ),
  };

  return (
    <div data-slot="bots-sidebar" className="flex min-h-0 flex-1 flex-col">
      {renamingBot ? (
        <RenameBotDialog bot={renamingBot} onClose={() => setRenamingBot(null)} />
      ) : null}
      <WorkSidebarList bots={section} />
    </div>
  );
}
