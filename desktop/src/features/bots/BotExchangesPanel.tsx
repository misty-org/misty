import { useCallback, useEffect, useMemo, useState } from "react";
import { Plus, RefreshCw } from "lucide-react";
import {
  ActivitySection,
  BotExchangeCard,
  Button,
  ChoiceGroup,
  Field,
  IconButton,
  OptionSelect,
  RowTools,
  Surface,
  Text,
  Textarea,
  notify,
  type BotExchangeStatus,
  type BotExchangeTaint,
} from "@misty-ui/desktop";
import { createBotExchangesApi } from "@misty/agent-kit/bots/botExchangesApi";
import type { BotExchangeKind, BotExchangeRecord } from "@misty/agent-kit/bots/botExchangeTypes";
import { sendBotToBot } from "@misty/agent-kit/bots/botErrands";
import { apiRequest } from "@api/client/request";
import { signHostRequest } from "@features/account/remoteDevices";
import { useBotsStore, type StoredBotRecord } from "@features/agents/sessions";
import { errorText } from "@shared/lib/format";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { formatDollarsCents } from "@misty/agent-kit/bots/botCardWords";
import { botsPath } from "./botChats";
import { useBotNews } from "./useBotNews";

const KIND_OPTIONS = [
  { value: "ask" as const, label: "Ask" },
  { value: "delegate" as const, label: "Give job" },
];

function mapExchangeStatus(state: BotExchangeRecord["state"]): BotExchangeStatus {
  switch (state) {
    case "pending_approval":
      return "blocked";
    case "queued":
      return "pending";
    case "running":
      return "running";
    case "completed":
      return "completed";
    default:
      return "failed";
  }
}

export function BotExchangesPanel({
  bot,
  deviceNameOf,
}: {
  bot: StoredBotRecord;
  deviceNameOf: (deviceId: string) => string;
}) {
  const botsById = useBotsStore((state) => state.botsById);
  const api = useMemo(() => createBotExchangesApi(apiRequest), []);
  const [exchanges, setExchanges] = useState<BotExchangeRecord[]>([]);
  const [composing, setComposing] = useState(false);
  const [kind, setKind] = useState<BotExchangeKind>("ask");
  const [targetBotId, setTargetBotId] = useState("");
  const [prompt, setPrompt] = useState("");
  const [busy, setBusy] = useState(false);

  const otherBots = useMemo(
    () =>
      Object.values(botsById)
        .filter((item) => !item.archived && item.botId !== bot.botId)
        .sort((a, b) => a.name.localeCompare(b.name)),
    [bot.botId, botsById],
  );

  const loadExchanges = useCallback(async () => {
    try {
      const rows = await api.listExchanges({ botId: bot.botId, limit: 30 });
      setExchanges(rows);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }, [api, bot.botId]);

  useEffect(() => {
    void loadExchanges();
  }, [loadExchanges]);
  useBotNews("bot_exchange", loadExchanges);

  async function handleStartExchange() {
    const target = botsById[targetBotId];
    if (!target || !prompt.trim()) return;
    setBusy(true);
    try {
      const { chatId } = await sendBotToBot(apiRequest, signHostRequest, {
        kind,
        from: { id: bot.botId, name: bot.name, default_device_id: bot.defaultDeviceId },
        to: { id: target.botId, name: target.name },
        text: prompt,
      });
      notify({
        message:
          kind === "ask"
            ? `${bot.name} is asking ${target.name}`
            : `${bot.name} is handing it over`,
        action: {
          label: "Open",
          onSelect: () => requestOpenRoute(botsPath({ bot: bot.botId, chat: chatId })),
        },
      });
      setPrompt("");
      setComposing(false);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <ActivitySection
      title="Bot exchanges"
      subject={exchanges.length > 0 ? String(exchanges.length) : undefined}
      end={
        <RowTools>
          <IconButton label="Refresh exchanges" onClick={() => void loadExchanges()}>
            <RefreshCw />
          </IconButton>
          {otherBots.length > 0 ? (
            <IconButton label="New Bot exchange" onClick={() => setComposing((v) => !v)}>
              <Plus />
            </IconButton>
          ) : null}
        </RowTools>
      }
    >
      <div className="flex flex-col gap-3" data-testid="bot-exchanges-panel">
        {composing ? (
          <Surface tone="card" edge="hairline" radius="xl" className="flex flex-col gap-3 p-3">
            <Field label="Target Bot">
              <OptionSelect
                aria-label="Target Bot"
                value={targetBotId}
                options={otherBots.map((item) => ({ value: item.botId, label: item.name }))}
                onValueChange={setTargetBotId}
              />
            </Field>
            <Field label="Kind">
              <ChoiceGroup<BotExchangeKind>
                label="Exchange kind"
                value={kind}
                options={KIND_OPTIONS}
                onChange={setKind}
              />
            </Field>
            <Field label={kind === "ask" ? "Question" : "Job"}>
              <Textarea
                rows={3}
                value={prompt}
                placeholder={
                  kind === "ask" ? "Ask the other Bot..." : "Describe the job to hand off..."
                }
                onChange={(e) => setPrompt(e.target.value)}
              />
            </Field>
            <div className="flex items-center justify-between gap-2">
              <Button size="sm" variant="secondary" onClick={() => setComposing(false)}>
                Cancel
              </Button>
              <Button
                size="sm"
                variant="primary"
                disabled={busy || !targetBotId || !prompt.trim()}
                onClick={() => void handleStartExchange()}
              >
                {kind === "ask" ? "Ask Bot" : "Give job"}
              </Button>
            </div>
          </Surface>
        ) : null}

        {exchanges.length === 0 ? (
          <Text size="meta" tone="muted">
            No exchanges with other Bots yet.
          </Text>
        ) : (
          exchanges.map((ex) => {
            const senderBot = botsById[ex.from_bot_id];
            const receiverBot = botsById[ex.to_bot_id];
            const taints: BotExchangeTaint[] = [
              ...(ex.taint_private ? (["private"] as const) : []),
              ...(ex.taint_outside ? (["from_outside"] as const) : []),
            ];
            return (
              <BotExchangeCard
                key={ex.id}
                sender={{
                  id: ex.from_bot_id,
                  // One of the person's own chats is no Bot and has no name here.
                  name: ex.from_bot_id ? senderBot?.name || ex.from_bot_id : "One of your chats",
                  seed: ex.from_bot_id || ex.id,
                }}
                receiver={{
                  id: ex.to_bot_id,
                  name: receiverBot?.name || ex.to_bot_id,
                  seed: ex.to_bot_id,
                }}
                kind={ex.kind === "ask" ? "asked" : "gave_job"}
                prompt={ex.prompt}
                response={ex.response || undefined}
                status={mapExchangeStatus(ex.state)}
                taints={taints}
                device={ex.device_id ? deviceNameOf(ex.device_id) : undefined}
                duration={ex.working_seconds > 0 ? `${ex.working_seconds}s` : undefined}
                cost={formatDollarsCents(ex.cost_cents)}
                timestamp={new Date(ex.created_at).toLocaleString()}
              />
            );
          })
        )}
      </div>
    </ActivitySection>
  );
}
