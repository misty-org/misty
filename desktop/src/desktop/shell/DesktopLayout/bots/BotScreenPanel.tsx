import { useEffect, useRef, useState } from "react";
import { Hand, Lock, MonitorOff } from "lucide-react";
import { Button, ChoiceGroup, EmptyState, Text, notify } from "@misty-ui/desktop";
import { localPageKey, useLocalPageGeometry } from "@/features/agents";
import { useBrowserRuntimeStore } from "@/features/app-windows";
import { usePresentedPageHost } from "@/features/browser";
import type { StoredBotRecord } from "@/features/sessions";
import {
  captureBotWatchFrame,
  takeOverBotBrowser,
  type BotWatchFrame,
} from "@/native/agentControl";
import { errorText } from "@/shared/lib/format";
import { browserAvailable } from "@/shared/platform/os";
import { BotComputerScreen } from "./BotComputerScreen";
import type { BotComputer } from "./useComputers";

/** The real page, for the owner to click and type in. */
function LivePage({ tabId }: { tabId: string }) {
  const host = useRef<HTMLDivElement>(null);
  const pageKey = localPageKey(tabId);
  const presented = useBrowserRuntimeStore((state) => Boolean(state.presented[pageKey]));
  usePresentedPageHost(pageKey, presented);
  useLocalPageGeometry(host, tabId);
  return (
    <div
      ref={host}
      data-browser-page-host=""
      data-browser-page-awaiting={!presented ? "" : undefined}
      data-browser-page-presented={presented ? "" : undefined}
      className="min-h-0 min-w-0 flex-1"
    />
  );
}

type ScreenProps = { bot: StoredBotRecord; computer: BotComputer; signInTab: string };
type Shown = "computer" | "browser";

const screens: { value: Shown; label: string }[] = [
  { value: "computer", label: "Computer" },
  { value: "browser", label: "Browser" },
];

/** What a Bot has on its screen. One with a computer of its own has two: that one, and Misty's browser. */
export function BotScreenPanel(props: ScreenProps) {
  const [shown, setShown] = useState<Shown>("computer");
  if (!props.bot.card.own_computer || !props.computer.here || props.signInTab)
    return <BrowserScreen {...props} />;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 px-3 pt-2">
        <ChoiceGroup<Shown>
          label="Which screen"
          value={shown}
          options={screens}
          onChange={setShown}
        />
      </div>
      {shown === "computer" ? <BotComputerScreen bot={props.bot} /> : <BrowserScreen {...props} />}
    </div>
  );
}

/**
 * The page a Bot is on, to watch it or take over. A sign-in page is never pictured: the owner opens it as `signInTab` and
 * types in the page itself.
 */
function BrowserScreen({ bot, computer, signInTab }: ScreenProps) {
  const watchable = computer.here && browserAvailable();
  const [frame, setFrame] = useState<BotWatchFrame | null>(null);
  const [mine, setMine] = useState("");
  const [busy, setBusy] = useState(false);
  const accountId = bot.account || "local";
  const { botId } = bot;
  const watching = watchable && !signInTab && !mine;

  useEffect(() => {
    if (!watching) return;
    let live = true;
    const look = () =>
      void captureBotWatchFrame({ accountId, botId })
        .then((next) => live && setFrame(next))
        .catch(() => undefined);
    look();
    const timer = window.setInterval(look, 1_000);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  }, [accountId, botId, watching]);

  // Leaving the panel hands the page back, so a Bot never stays paused behind a closed panel.
  useEffect(() => {
    if (!mine) return;
    return () =>
      void takeOverBotBrowser({ accountId, botId, paused: false }).catch(() => undefined);
  }, [accountId, botId, mine]);

  const takeOver = async (tab: string) => {
    setBusy(true);
    try {
      await takeOverBotBrowser({ accountId, botId, paused: true });
      setMine(tab);
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setBusy(false);
    }
  };

  if (!watchable)
    return (
      <EmptyState
        icon={MonitorOff}
        title={
          computer.here
            ? "Websites need a Mac for now"
            : `${bot.name} browses on ${computer.name || "its computer"}`
        }
        line="Open Misty there to watch it or take over."
        explain={!computer.here}
      />
    );
  if (signInTab) return <LivePage key={signInTab} tabId={signInTab} />;
  if (!frame) return <EmptyState icon={MonitorOff} title={`${bot.name} has no page open`} />;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center justify-between gap-2 p-3">
        <div className="flex min-w-0 flex-1 flex-col">
          <Text size="control" weight="medium">
            {frame.title || frame.url}
          </Text>
          {frame.title ? (
            <Text size="meta" tone="muted">
              {frame.url}
            </Text>
          ) : null}
        </div>
        {mine ? (
          <Button size="sm" variant="primary" onClick={() => setMine("")}>
            Hand back
          </Button>
        ) : (
          <Button size="sm" icon={Hand} disabled={busy} onClick={() => void takeOver(frame.tabId)}>
            Take over
          </Button>
        )}
      </div>
      {mine ? (
        <LivePage key={mine} tabId={mine} />
      ) : frame.isSigninPage ? (
        <EmptyState
          icon={Lock}
          title="A sign-in page is open"
          line="It is never pictured here. Take over to use it."
          explain
        />
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-3">
          <img
            src={`data:image/png;base64,${frame.pngBase64}`}
            alt={frame.title || "The page this Bot is on"}
            className="w-full rounded-md"
          />
        </div>
      )}
    </div>
  );
}
