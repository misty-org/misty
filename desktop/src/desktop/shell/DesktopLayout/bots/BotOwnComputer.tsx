import { useCallback, useEffect, useState } from "react";
import { Button, SettingsRow, Switch, Text, useConfirmDelete } from "@misty/ui";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import {
  botComputerState,
  prepareBotComputer,
  resetBotComputer,
  type BotComputerState,
} from "@/native/bot_computer";
import { formatBytes } from "@/shared/lib/format";
import { saveBotChange } from "./bot_cards";
import type { BotComputer } from "./use_computers";

function stateWords(state: BotComputerState): string {
  const doing =
    state.state === "getting"
      ? state.download_bytes
        ? `Downloading, ${Math.min(99, Math.floor((state.got_bytes / state.download_bytes) * 100))}%`
        : "Downloading"
      : { none: "Not used yet", starting: "Starting", running: "On", stopped: "Off" }[state.state];
  return state.bytes ? `${doing}, ${formatBytes(state.bytes)}` : doing;
}

/** Whether a Bot works in a small computer of its own, what that one is doing, and the way to erase it. */
export function BotOwnComputer({ bot, computer }: { bot: StoredBotRecord; computer: BotComputer }) {
  const { botId } = bot;
  const on = Boolean(bot.card.own_computer);
  const { here } = computer;
  const [state, setState] = useState<BotComputerState | null>(null);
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
      .catch(() => undefined);
  };

  const shown = here ? state : null;
  const cannot = shown && !shown.available ? shown.reason : "";
  const size =
    shown && !on && shown.state === "none" && shown.download_bytes
      ? ` Downloads ${formatBytes(shown.download_bytes)} the first time.`
      : "";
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
          <Button
            size="sm"
            disabled={!shown.bytes}
            onClick={() =>
              void confirm({
                title: `Reset ${bot.name}’s computer?`,
                what: "Everything on it is erased for good. Its chat, its settings and your own files stay.",
                confirmLabel: "Reset",
                onConfirm: () => resetBotComputer(botId).then(read),
              })
            }
          >
            Reset
          </Button>
        </SettingsRow>
      ) : null}
      {dialog}
    </>
  );
}
