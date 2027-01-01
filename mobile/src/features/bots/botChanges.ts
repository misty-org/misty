import type { BotCardSpec, SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { useBots, type BotChange } from "@/state/botStore";
import { reasonOf } from "@/state/reason";
import { say } from "@/features/settings/notices/passing";

/** What a change takes away, so Undo can put it back. */
export const before = (bot: SignedBotRecord, { name, avatar, card }: BotChange): BotChange => ({
  ...(name === undefined ? {} : { name: bot.name }),
  ...(avatar === undefined ? {} : { avatar: bot.avatar }),
  ...(card ? { card: Object.fromEntries((Object.keys(card) as (keyof BotCardSpec)[]).map((key) => [key, bot.card[key]])) as Partial<BotCardSpec> } : {}),
});

const failed = (id: string) => (reason: unknown) => say({ id, tone: "error", message: reasonOf(reason) });

/** Says what was done, with the way back. */
export const sayDone = (id: string, message: string, undo: () => Promise<unknown>) =>
  say({ id, message, action: { label: "Undo", onPress: () => void undo().catch(failed(id)) } });

/** Saves a change to a Bot at once. */
export async function saveBot(bot: SignedBotRecord, change: BotChange, message: string) {
  const id = `bot:${bot.id}`;
  const back = before(bot, change);
  try {
    await useBots.getState().changeBot(bot, change);
    sayDone(id, message, () => useBots.getState().changeBot(bot, back));
    return true;
  } catch (reason) {
    failed(id)(reason);
    return false;
  }
}

/** Deletes a Bot. It comes back with Undo, with its schedules. */
export async function deleteBot(bot: SignedBotRecord) {
  const id = `bot:${bot.id}`;
  try {
    const bringBack = await useBots.getState().archiveBot(bot);
    sayDone(id, `Deleted ${bot.name}`, bringBack);
    return true;
  } catch (reason) {
    failed(id)(reason);
    return false;
  }
}
