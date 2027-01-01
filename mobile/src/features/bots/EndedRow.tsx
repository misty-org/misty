import type { WaitingItem } from "@misty/agent-kit/bots/waiting";
import { ChatRow, StateMark } from "@misty-ui/mobile";
import { shortTime } from "@/features/spaces/chats/time";
import { useBots } from "@/state/botStore";
import { BotFace } from "./BotRow";

/** Work that is done or stuck, until its chat was opened. */
export function EndedRow({ item, onPress }: { item: WaitingItem; onPress: () => void }) {
  const bot = useBots((state) => state.bots.find(({ id }) => id === item.bot_id));
  const failed = item.kind === "failed";
  const said = failed ? "Is stuck" : "Is done";
  return (
    <ChatRow
      face={<BotFace bot={bot ?? { id: item.run_id, avatar: "" }} size={36} />}
      name={bot?.name ?? "Your agent"}
      line={item.title || item.detail || said}
      when={shortTime(Date.parse(item.created_at))}
      hint={said}
      end={<StateMark state={failed ? "failed" : "done"} />}
      onPress={onPress}
    />
  );
}
