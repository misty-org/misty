import { BotIcon, Press, StateMark, Text, useLargeText, type RunState } from "@misty/ui-native";
import { View } from "react-native";
import type { BotRecord } from "@misty/work/bots/bot_identity";
import { shortTime } from "@/chats/time";
import { useBots } from "@/model/bot_store";
import { useStore } from "@/model/store";
import { lineOf, stateOf } from "@/model/turn_reading";

const faces = { waiting: "needs_you", working: "working", failed: "idle", done: "idle", idle: "idle" } as const;

/** What a Bot is doing: its own thread first, then what it runs on other devices. */
export function useBotState(bot?: BotRecord): RunState {
  const thread = useStore((state) => state.conversations.find((item) => item.id === bot?.sessionId));
  const asks = useBots((state) => Object.values(state.deviceWork).some((item) => item.botId === bot?.botId && item.status === "needs_input"));
  return asks ? "waiting" : thread ? stateOf(thread) : "idle";
}

/** A Bot's face, moving with what it does. */
export const BotFace = ({ bot, state = "idle", size = 27 }: { bot: BotRecord; state?: RunState; size?: number }) => (
  <BotIcon seed={bot.botId} variant={bot.avatar ?? undefined} size={size} state={faces[state]} />
);

export function BotRow({ bot, onPress }: { bot: BotRecord; onPress: () => void }) {
  const thread = useStore((state) => state.conversations.find((item) => item.id === bot.sessionId));
  const computer = useStore((state) => state.computers.find((item) => item.id === bot.deviceId));
  const state = useBotState(bot);
  const large = useLargeText();
  const name = computer?.name ?? bot.deviceName;
  const own = thread && stateOf(thread) === "waiting";
  const line = state === "waiting" && !own ? "Something it runs on a device needs an answer" : thread?.turns.length || thread?.queued.length ? lineOf(thread, name) : "Nothing asked yet";
  const at = thread?.turns.length ? <Text size="meta" tone="muted" className="tabular-nums">{shortTime(Date.parse(thread.updated_at))}</Text> : null;
  return (
    <Press scrolls wash="bg-row-active" className="flex-row gap-3 px-4 py-2.5" onPress={onPress}>
      <View className="-mx-[3px]"><BotFace bot={bot} state={state} /></View>
      <View className="min-w-0 flex-1 gap-px">
        <View className="flex-row items-center gap-2">
          <Text oneLine={!large} tone="bright" weight="medium" className="min-w-0 flex-1">{bot.name}</Text>
          {large ? null : at}
        </View>
        <View className="flex-row items-center gap-2">
          <Text oneLine={!large} size="meta" tone={state === "waiting" || state === "failed" ? state : "default"} className="min-w-0 flex-1">{line}</Text>
          {state === "idle" ? null : <StateMark state={state} />}
        </View>
        <Text oneLine size="caption" tone="muted">{computer?.online ? name : `${name}, asleep or offline`}</Text>
        {large ? at : null}
      </View>
    </Press>
  );
}
