import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { Badge, BotIcon, Press, StateMark, Text, useLargeText, type RunState } from "@misty/ui-native";
import { View } from "react-native";
import { shortTime } from "@/chats/time";
import { useBots } from "@/model/bot_store";
import { useStore } from "@/model/store";
import { lineOf, stateOf } from "@/model/turn_reading";

const faces = { waiting: "needs_you", working: "working", failed: "idle", done: "idle", idle: "idle" } as const;

/** What a Bot is doing: pending approval questions first, then active jobs, then its thread. */
export function useBotState(bot?: SignedBotRecord): RunState {
  const thread = useStore((state) => state.conversations.find((item) => item.id === bot?.thread_id));
  const pendingQuestion = useBots((state) =>
    bot ? state.questions.some((q) => q.bot_id === bot.id && q.state === "pending") : false,
  );
  const activeJob = useBots((state) =>
    bot ? (state.jobsByBot[bot.id] ?? []).find((j) => j.state === "running" || j.state === "waiting") : undefined,
  );
  if (pendingQuestion || activeJob?.state === "waiting") return "waiting";
  if (activeJob?.state === "running") return "working";
  return thread ? stateOf(thread) : "idle";
}

/** A Bot's face, moving with what it does. */
export const BotFace = ({ bot, state = "idle", size = 27 }: { bot: SignedBotRecord; state?: RunState; size?: number }) => (
  <BotIcon seed={bot.id} variant={bot.avatar || undefined} size={size} state={faces[state]} />
);

export function BotRow({ bot, active, onPress }: { bot: SignedBotRecord; /** It is open beside the list. */ active?: boolean; onPress: () => void }) {
  const thread = useStore((state) => state.conversations.find((item) => item.id === bot.thread_id));
  const computer = useStore((state) =>
    bot.default_device_id ? state.computers.find((item) => item.id === bot.default_device_id) : undefined,
  );
  const pendingCount = useBots(
    (state) => state.questions.filter((q) => q.bot_id === bot.id && q.state === "pending").length,
  );
  const state = useBotState(bot);
  const large = useLargeText();
  const deviceLabel = computer
    ? computer.online
      ? computer.name
      : `${computer.name}, asleep or offline`
    : bot.default_device_id
      ? `${bot.default_device_id}, offline`
      : "Choose computer per run";

  const line =
    pendingCount > 0
      ? `${pendingCount} ${pendingCount === 1 ? "question needs" : "questions need"} your answer`
      : thread?.turns.length || thread?.queued.length
        ? lineOf(thread, computer?.name ?? "Its computer")
        : bot.card?.job || bot.instructions || "Nothing asked yet";

  const at = thread?.turns.length ? (
    <Text size="meta" tone="muted" className="tabular-nums">
      {shortTime(Date.parse(thread.updated_at))}
    </Text>
  ) : null;

  return (
    <Press scrolls active={active} wash="bg-row-active" className="flex-row gap-3 px-4 py-2.5" onPress={onPress}>
      <View className="-mx-[3px]">
        <BotFace bot={bot} state={state} />
      </View>
      <View className="min-w-0 flex-1 gap-px">
        <View className="flex-row items-center gap-2">
          <Text oneLine={!large} tone="bright" weight="medium" className="min-w-0 flex-1">
            {bot.name}
          </Text>
          {bot.requires_reconfirm ? <Badge label="Re-sign" tone="amber" /> : null}
          {large ? null : at}
        </View>
        <View className="flex-row items-center gap-2">
          <Text
            oneLine={!large}
            size="meta"
            tone={state === "waiting" || state === "failed" ? state : "default"}
            className="min-w-0 flex-1"
          >
            {line}
          </Text>
          {state === "idle" ? null : <StateMark state={state} />}
        </View>
        <Text oneLine size="caption" tone="muted">
          {deviceLabel}
        </Text>
        {large ? at : null}
      </View>
    </Press>
  );
}
