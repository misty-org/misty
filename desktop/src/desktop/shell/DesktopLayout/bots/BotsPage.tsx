import { useCallback, useEffect, useMemo, useState } from "react";
import { ListTree, MonitorPlay, Phone, SlidersHorizontal, Users, X } from "lucide-react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  Button,
  ChannelHeader,
  EmptyState,
  FramedBar,
  FramedPage,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  PaneLoading,
  Text,
  notify,
  type ActionBarItem,
  type FramedPageColumn,
} from "@misty/ui";
import { botSummary } from "@misty/work/bots/bot_conversations";
import { startVoiceCall } from "@/features/agents/voice_calls";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { useAuth } from "@/features/account";
import { OwnerQuestion, useActionQuestions } from "@/features/agents";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { finishBotSiteSignIn, openBotSiteSignIn } from "@/native/agent_control";
import { errorText } from "@/shared/lib/format";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { CloseSplit } from "@/desktop/shell/DesktopLayout/build-page/CloseSplit";
import { workflowsPath } from "@/desktop/shell/DesktopLayout/workflows/workflow_paths";
import { showChatOf } from "./agent_chat";
import { archiveBot, cloneBot, removeBot } from "./bot_cards";
import { botsPath, botsPlace, refreshWaiting, useBotChats } from "./bot_chats";
import { BotChat } from "./BotChat";
import { useBotDetailedView } from "./BotChatEnhancements";
import { BotItems, RenameBotDialog } from "./BotItems";
import { BotWorkersOverviewDialog } from "./BotWorkersPanel";
import { BotScreenPanel } from "./BotScreenPanel";
import { BotSettings, type BotSettingsTab } from "./BotSettings";
import { NewBotChat } from "./NewBotChat";
import { computerOf, useComputers, type Computers } from "./use_computers";

type Side = "" | "settings" | "screen";

/** A sign-in page that is open for the owner. One a job asked for is finished by its question card. */
interface SignIn {
  tabId: string;
  asked: boolean;
}

/** What an agent outside Bots asked, answered here with the way back to its chat. */
function AgentQuestion({ id }: { id: string }) {
  const navigate = useNavigate();
  const item = useBotChats((state) => state.waiting.find((one) => one.id === id));
  const loaded = useBotChats((state) => state.loaded);
  if (!item?.question)
    return loaded ? (
      <EmptyState title="That was answered already" />
    ) : (
      <PaneLoading label="Loading what waits for you" />
    );
  const session = item.session_id || item.question.session_id;
  const openChat = () => {
    const route = showChatOf(session);
    if (route) void navigate(route);
    else notify({ message: "Its chat isn’t on this computer yet." });
  };
  return (
    <div className="flex w-full flex-col gap-3 px-(--ui-page-inset) py-4">
      <OwnerQuestion
        question={item.question}
        name="Your agent"
        onAnswered={() => {
          void refreshWaiting().catch(() => undefined);
          void navigate(botsPath(), { replace: true });
        }}
      />
      {session ? (
        <div>
          <Button onClick={openChat}>Open its chat</Button>
        </div>
      ) : null}
    </div>
  );
}

function useSide(bot: StoredBotRecord | undefined) {
  const [side, setSide] = useState<Side>("");
  const [tab, setTab] = useState<BotSettingsTab>("about");
  const [signIn, setSignIn] = useState<SignIn | null>(null);
  const [busy, setBusy] = useState(false);
  const botId = bot?.botId ?? "";
  const accountId = bot?.account || "local";
  // Another Bot starts with its chat alone.
  const [shown, setShown] = useState(botId);
  if (shown !== botId) {
    setShown(botId);
    setSide("");
    setSignIn(null);
  }

  const start = async (origin: string) => {
    try {
      const opened = await openBotSiteSignIn({ accountId, botId, origin });
      setSignIn({ tabId: opened.tabId, asked: false });
      setSide("screen");
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    }
  };
  const finish = async (done: boolean) => {
    if (!signIn) return;
    setBusy(true);
    try {
      await finishBotSiteSignIn({ accountId, botId, tabId: signIn.tabId, done });
      setSignIn(null);
      setSide("settings");
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };
  const showAsked = useCallback((tabId: string) => {
    setSignIn(tabId ? { tabId, asked: true } : null);
    setSide(tabId ? "screen" : "");
  }, []);
  const showSettings = useCallback((next: BotSettingsTab) => {
    setTab(next);
    setSide("settings");
  }, []);
  return { side, setSide, tab, setTab, signIn, busy, start, finish, showAsked, showSettings };
}

function sideColumn(
  bot: StoredBotRecord,
  computers: Computers,
  state: ReturnType<typeof useSide>,
): FramedPageColumn | null {
  const { side, signIn } = state;
  if (!side) return null;
  const close = () => {
    if (signIn && !signIn.asked) void state.finish(false);
    else state.setSide("");
  };
  const screen = side === "screen";
  return {
    id: screen ? "bot-screen" : "bot-settings",
    label: screen ? "Resize the screen" : "Resize the settings",
    width: screen ? 520 : 380,
    minWidth: screen ? 360 : 320,
    maxWidth: screen ? 1100 : 560,
    narrow: "cover",
    onClose: close,
    header: (
      <FramedBar
        start={
          <Text size="control" weight="semibold" tone="bright">
            {signIn ? "Sign in" : screen ? `${bot.name}’s screen` : `${bot.name}’s settings`}
          </Text>
        }
      >
        {signIn && !signIn.asked ? (
          <Button
            size="sm"
            variant="primary"
            disabled={state.busy}
            onClick={() => void state.finish(true)}
          >
            Done
          </Button>
        ) : null}
        <IconButton label="Close" onClick={close}>
          <X />
        </IconButton>
      </FramedBar>
    ),
    headerLine: false,
    content: screen ? (
      <BotScreenPanel
        key={bot.botId}
        bot={bot}
        computer={computerOf(computers, bot.defaultDeviceId)}
        signInTab={signIn?.tabId ?? ""}
      />
    ) : (
      <BotSettings
        key={bot.botId}
        bot={bot}
        computers={computers}
        tab={state.tab}
        onTab={state.setTab}
        onSignIn={(origin) => void state.start(origin)}
      />
    ),
  };
}

/**
 * A Bot: the chat, header and composer a thread of Build has. What only a Bot has, its screen and
 * its settings, opens beside the chat. The sidebar lists the Bots.
 */
function BotPlace({ route, tabId }: { route: string; tabId: string }) {
  const navigate = useNavigate();
  const account = useAuth().user?.id ?? "";
  const computers = useComputers();
  const botsById = useBotsStore((state) => state.botsById);
  const ready = useBotsStore((state) => state.hydrated);
  const chats = useBotChats((state) => state.chats);
  const bots = useMemo(() => Object.values(botsById).filter((bot) => !bot.archived), [botsById]);
  const place = botsPlace(route);
  const shown = useWorkspaceViewShown();
  const onScreen = useLocation().pathname === botsPath() && shown;

  const newestBot = useMemo(
    () =>
      bots.toSorted((a, b) =>
        (botSummary(chats, b.botId).chat?.last_at ?? "").localeCompare(
          botSummary(chats, a.botId).chat?.last_at ?? "",
        ),
      )[0],
    [bots, chats],
  );
  const elsewhere = place.making || Boolean(place.waiting);
  const bot = elsewhere ? undefined : place.bot ? botsById[place.bot] : newestBot;
  // A Bot has one chat. Only what it does for a group is somewhere else, and a question there links to it.
  const forGroup = chats.find(
    (item) => item.id === place.chat && item.bot_id === bot?.botId && item.group_id,
  );
  const chatId = forGroup?.id ?? bot?.sessionId ?? "";
  const computer = computerOf(computers, bot?.defaultDeviceId ?? null);
  const state = useSide(bot);
  const { detailed, setDetailed } = useBotDetailedView(bot?.botId ?? "");
  const toggle = (side: Side) => state.setSide(state.side === side ? "" : side);
  const [renaming, setRenaming] = useState(false);
  const [workersOpen, setWorkersOpen] = useState(false);
  useWorkspaceViewTitleSafe(tabId, bot?.name ?? (place.waiting ? "Your agent asks" : "New Bot"));

  // The Bot on screen stays the same one when another moves up in the list. A page behind another one moves nobody.
  useEffect(() => {
    if (!onScreen || !bot || place.bot) return;
    void navigate(botsPath({ bot: bot.botId }), { replace: true });
  }, [bot, navigate, onScreen, place.bot]);

  // The panel over the window leaves this chat's questions to the chat.
  const openBotChat = onScreen ? chatId : "";
  useEffect(() => {
    useActionQuestions.setState({ openBotChat });
    return () => useActionQuestions.setState({ openBotChat: "" });
  }, [openBotChat]);

  const editSchedule = useCallback(
    (automation?: string) =>
      requestOpenRoute(
        automation
          ? workflowsPath({ view: "workflow", id: automation })
          : workflowsPath({ view: "chat" }),
      ),
    [],
  );

  const work = place.waiting ? (
    <AgentQuestion id={place.waiting} />
  ) : !ready ? (
    <PaneLoading label="Loading your Bots" />
  ) : bot ? (
    <BotChat
      key={`${bot.botId}:${chatId}`}
      bot={bot}
      chatId={chatId}
      computer={computer}
      showAllSteps={detailed}
      onShowAllSteps={() => setDetailed(true)}
      onAbout={() => state.showSettings("about")}
      onEditSchedule={editSchedule}
      onSignInPage={state.showAsked}
    />
  ) : place.bot && !place.making ? (
    <EmptyState
      title="This Bot was deleted"
      action={{
        label: "Show your Bots",
        onClick: () => void navigate(botsPath(), { replace: true }),
      }}
    />
  ) : (
    <NewBotChat
      key={`new:${place.fromThread}:${place.seedTitle}:${place.seedJob}`}
      account={account}
      computers={computers}
      seedTitle={place.seedTitle || undefined}
      fromThread={place.fromThread || undefined}
      seedJob={place.seedJob || undefined}
    />
  );

  const actions: ActionBarItem[] = [
    {
      id: "screen",
      icon: MonitorPlay,
      label: "Screen",
      priority: 4,
      pressed: state.side === "screen",
      onSelect: () => toggle("screen"),
    },
    {
      id: "settings",
      icon: SlidersHorizontal,
      label: "Settings",
      priority: 3,
      pressed: state.side === "settings",
      onSelect: () => toggle("settings"),
    },
  ];

  const header = (
    <ChannelHeader
      name={bot?.name ?? (place.waiting ? "Your agent asks" : "New Bot")}
      menu={
        bot ? (
          <>
            <MenuItem
              icon={Phone}
              label="Start voice call"
              onSelect={() => startVoiceCall(chatId)}
            />
            <MenuItem icon={Users} label="Running workers" onSelect={() => setWorkersOpen(true)} />
            <MenuCheckItem
              icon={ListTree}
              label="Show all steps"
              checked={detailed}
              closeOnSelect
              onCheckedChange={setDetailed}
            />
            <MenuSeparator />
            <BotItems
              archived={Boolean(bot.archived)}
              onRename={() => setRenaming(true)}
              onClone={() =>
                void cloneBot(bot).then((copy) => {
                  if (copy) void navigate(botsPath({ bot: copy.botId }));
                })
              }
              onArchive={() =>
                void archiveBot(bot, !bot.archived).then((ok) => {
                  if (ok && !bot.archived) void navigate(botsPath(), { replace: true });
                })
              }
              onDelete={() =>
                void removeBot(bot).then((gone) => {
                  if (gone) void navigate(botsPath(), { replace: true });
                })
              }
            />
          </>
        ) : undefined
      }
      actions={bot ? actions : undefined}
      end={<CloseSplit tabId={tabId} />}
    />
  );

  return (
    <FramedPage
      autoSaveId="bots"
      header={header}
      headerLine={false}
      end={bot ? sideColumn(bot, computers, state) : null}
    >
      {renaming && bot ? <RenameBotDialog bot={bot} onClose={() => setRenaming(false)} /> : null}
      <BotWorkersOverviewDialog
        open={workersOpen}
        focusBotId={bot?.botId}
        onClose={() => setWorkersOpen(false)}
      />
      {work}
    </FramedPage>
  );
}

/** The Bots page. */
export function BotsPage(props: { route: string; tabId: string }) {
  return <BotPlace {...props} />;
}
