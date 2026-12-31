export type Modifier = "meta" | "ctrl" | "alt" | "shift";

/** The modifier keys held down on a phone's key bar. `once` lasts for one key, and `kept` until it is tapped again. */
export type Held = Partial<Record<Modifier, "once" | "kept">>;

/** What is held after a tap on a modifier: for one key, then kept, then let go. */
export function tapped(held: Held, key: Modifier): Held {
  const { [key]: now, ...others } = held;
  return now === "kept" ? others : { ...others, [key]: now ? "kept" : "once" };
}

/** What is still held after another key. */
export function afterKey(held: Held): Held {
  return Object.fromEntries(Object.entries(held).filter(([, how]) => how === "kept"));
}
