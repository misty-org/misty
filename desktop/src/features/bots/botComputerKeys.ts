import type { BotComputerInput } from "@api/native/botComputer";

const names: Record<string, string> = {
  Enter: "Return",
  Backspace: "BackSpace",
  Delete: "Delete",
  Tab: "Tab",
  Escape: "Escape",
  Home: "Home",
  End: "End",
  PageUp: "Page_Up",
  PageDown: "Page_Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ArrowUp: "Up",
  ArrowDown: "Down",
  " ": "space",
};

type Pressed = Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">;

/** A key the owner pressed, as the Bot's Linux computer knows it. Nothing for one it has no use for. */
export function keyInput(event: Pressed): BotComputerInput | null {
  const { key } = event;
  // A Mac's Command does there what Control does.
  const ctrl = event.ctrlKey || event.metaKey;
  if ([...key].length === 1 && !ctrl) return { kind: "text", text: key };
  const plain = /^[a-z0-9]$/i.test(key) ? key.toLowerCase() : undefined;
  const name = names[key] ?? (/^F([1-9]|1[0-2])$/.test(key) ? key : plain);
  if (!name) return null;
  const held = [ctrl && "ctrl", event.altKey && "alt", event.shiftKey && "shift"].filter(Boolean);
  return { kind: "key", key: [...held, name].join("+") };
}

/** Paste comes as its own event, with the text. */
export const isPaste = (event: Pressed) =>
  (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "v";

/** Where on the real screen a point of its picture is. */
export function screenPoint(
  at: { clientX: number; clientY: number },
  shown: { left: number; top: number; width: number; height: number },
  picture: { width: number; height: number },
): [number, number] {
  const place = (offset: number, size: number, most: number) =>
    Math.max(0, Math.min(most - 1, Math.round((offset / Math.max(1, size)) * most)));
  return [
    place(at.clientX - shown.left, shown.width, picture.width),
    place(at.clientY - shown.top, shown.height, picture.height),
  ];
}
