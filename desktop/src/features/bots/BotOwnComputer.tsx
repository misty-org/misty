import { useCallback, useEffect, useState } from "react";
import { Moon, RotateCcw, SlidersHorizontal, Sun } from "lucide-react";
import { ActionBar, SettingsRow, Switch, Text, notify, useConfirmDelete } from "@misty-ui/desktop";
import { useBotsStore, type StoredBotRecord } from "@features/agents/sessions";
import {
  botComputerState,
  prepareBotComputer,
  resetBotComputer,
  sleepBotComputer,
  wakeBotComputer,
  type BotComputerState,
} from "@api/native/botComputer";
import { errorText, formatBytes } from "@shared/lib/format";
import { saveBotChange } from "./botCards";
import { BotComputerManageDialog } from "./BotOwnComputerPanels";
import type { BotComputer } from "./useComputers";

function stateWords(state: BotComputerState): string {
  const doing =
    state.state === "getting"
      ? state.download_bytes
        ? `Downloading, ${Math.min(99, Math.floor((state.got_bytes / state.download_bytes) * 100))}%`
        : "Downloading"
      : {
          none: "Not used yet",
          starting: "Starting",
          running: "On",
          sleeping: "Sleeping (state saved)",
          stopped: "Off",
        }[state.state];
  return state.bytes ? `${doing}, ${formatBytes(state.bytes)}` : doing;
}

/** Whether a Bot works in a small computer of its own, what that one is doing, sleep/wake, setup scripts, refused requests, and reset. */
export function BotOwnComputer({ bot, computer }: { bot: StoredBotRecord; computer: BotComputer }) {
  const { botId } = bot;
  const on = Boolean(bot.card.own_computer);
  const { here } = computer;
  const [state, setState] = useState<BotComputerState | null>(null);
  const [powerBusy, setPowerBusy] = useState(false);
  const [manageOpen, setManageOpen] = useState(false);
  const { confirm, dialog } = useConfirmDelete();

  const read = useCallback(
    () =>
      botComputerState(botId)
        .then(setState)
        .catch(() => undefined),
    [botId],
  );
  useEffect(() => {
    if (!here) return;
    void read();
    const timer = window.setInterval(() => void read(), 3_000);
    return () => window.clearInterval(timer);
  }, [here, read]);

  const flip = async (next: boolean) => {
    await saveBotChange(
      bot,
      { card: { own_computer: next || undefined } },
      next ? "It works in its own computer" : "It works in a locked folder again",
    );
    if (!here || !next || !useBotsStore.getState().botsById[botId]?.card.own_computer) return;
    await prepareBotComputer(botId)
      .then(setState)
      .catch((cause: unknown) => {
        notify({ message: errorText(cause), tone: "error" });
      });
  };

  const handleSleep = async () => {
    setPowerBusy(true);
    try {
      const next = await sleepBotComputer(botId);
      setState(next);
      notify({ message: `${bot.name}’s computer is sleeping with its disk snapshot preserved.` });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setPowerBusy(false);
    }
  };

  const handleWake = async () => {
    setPowerBusy(true);
    try {
      const next = await wakeBotComputer(botId);
      setState(next);
      notify({ message: `${bot.name}’s computer woke up.` });
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setPowerBusy(false);
    }
  };

  const shown = here ? state : null;
  const cannot = shown && !shown.available ? shown.reason : "";
  const size =
    shown && !on && shown.state === "none" && shown.download_bytes
      ? ` Downloads ${formatBytes(shown.download_bytes)} the first time.`
      : "";
  const canSleep = shown?.state === "running";
  const canWake = shown?.state === "sleeping" || shown?.state === "stopped";

  return (
    <>
      <SettingsRow
        label="Own computer"
        description={
          cannot || `Its commands and apps run in a small, separate Linux computer.${size}`
        }
      >
        <Switch
          aria-label="Own computer"
          checked={on}
          disabled={Boolean(cannot) && !on}
          onCheckedChange={(next) => void flip(next)}
        />
      </SettingsRow>
      {shown && (on || shown.bytes > 0) ? (
        <SettingsRow label="State" sub>
          <Text size="meta" tone="muted">
            {stateWords(shown)}
          </Text>
          <ActionBar
            label="Computer actions"
            size="sm"
            width="content"
            items={[
              ...(canSleep
                ? [
                    {
                      id: "sleep",
                      icon: Moon,
                      label: "Sleep",
                      variant: "secondary" as const,
                      priority: 3,
                      disabled: powerBusy,
                      onSelect: () => void handleSleep(),
                    },
                  ]
                : canWake
                  ? [
                      {
                        id: "wake",
                        icon: Sun,
                        label: "Wake",
                        variant: "secondary" as const,
                        priority: 3,
                        disabled: powerBusy || Boolean(cannot),
                        onSelect: () => void handleWake(),
                      },
                    ]
                  : []),
              {
                id: "manage",
                icon: SlidersHorizontal,
                label: "Setup & network",
                variant: "secondary",
                priority: 2,
                onSelect: () => setManageOpen(true),
              },
              {
                id: "reset",
                icon: RotateCcw,
                label: "Reset",
                priority: 1,
                disabled: !shown.bytes || powerBusy,
                onSelect: () =>
                  void confirm({
                    title: `Reset ${bot.name}’s computer?`,
                    what: "Everything on it is erased for good. Its chat, its settings and your own files stay.",
                    confirmLabel: "Reset",
                    onConfirm: () => resetBotComputer(botId).then(read),
                  }),
              },
            ]}
          />
        </SettingsRow>
      ) : null}
      <BotComputerManageDialog
        open={manageOpen}
        botId={botId}
        botName={bot.name}
        allowedHosts={bot.card.allowed_network_hosts ?? []}
        onClose={() => setManageOpen(false)}
      />
      {dialog}
    </>
  );
}
