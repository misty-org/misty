import { expect, it } from "vitest";
import { isPaste, keyInput, screenPoint } from "./bot_computer_keys";

const press = (
  key: string,
  held: Partial<Record<"ctrlKey" | "metaKey" | "altKey" | "shiftKey", boolean>> = {},
) => ({
  key,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  ...held,
});

it("types letters and presses keys by their Linux names", () => {
  expect(keyInput(press("É"))).toEqual({ kind: "text", text: "É" });
  expect(keyInput(press("A", { shiftKey: true }))).toEqual({ kind: "text", text: "A" });
  expect(keyInput(press("Enter"))).toEqual({ kind: "key", key: "Return" });
  expect(keyInput(press("Tab", { shiftKey: true }))).toEqual({ kind: "key", key: "shift+Tab" });
  expect(keyInput(press("F5"))).toEqual({ kind: "key", key: "F5" });
});

it("takes a Mac's Command for Control, and leaves out keys that only are held", () => {
  expect(keyInput(press("S", { metaKey: true }))).toEqual({ kind: "key", key: "ctrl+s" });
  expect(keyInput(press("Meta", { metaKey: true }))).toBeNull();
  expect(keyInput(press("Shift", { shiftKey: true }))).toBeNull();
  expect(isPaste(press("v", { metaKey: true }))).toBe(true);
  expect(isPaste(press("v"))).toBe(false);
});

it("finds the real point behind a smaller picture, and stays on the screen", () => {
  const shown = { left: 10, top: 20, width: 640, height: 400 };
  const picture = { width: 1280, height: 800 };
  expect(screenPoint({ clientX: 330, clientY: 220 }, shown, picture)).toEqual([640, 400]);
  expect(screenPoint({ clientX: 0, clientY: 900 }, shown, picture)).toEqual([0, 799]);
});
