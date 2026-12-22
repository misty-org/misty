import { readFileSync } from "node:fs";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, it } from "vitest";
import { herdrKeyboard } from "./herdr_keyboard";

const corpus = new Map(
  readFileSync("src/features/agents/context-panel/terminal/keyboard_protocol_corpus.tsv", "utf8")
    .split(/\r?\n/)
    .filter((row) => !!row && !row.startsWith("#"))
    .map((line) => {
      const [name, hex] = line.split("\t");
      return [name!, Buffer.from(hex!, "hex").toString("utf8")];
    }),
);
const cleanup: (() => void)[] = [];
afterEach(() => {
  for (const dispose of cleanup.splice(0)) dispose();
});
function session(local = true) {
  const term = new Terminal({ allowProposedApi: true });
  const field = document.createElement("textarea");
  Object.defineProperty(term, "textarea", { value: field });
  let active = true;
  const keyboard = herdrKeyboard(term, () => active, local);
  const data: string[] = [];
  const listener = term.onData((value) => data.push(value));
  cleanup.push(() => {
    keyboard.dispose();
    listener.dispose();
    term.dispose();
  });
  const issue = (control: string) => new Promise<void>((resolve) => term.write(control, resolve));
  const send = (key: string, code: string, options: KeyboardEventInit = {}, release = false) =>
    keyboard.handle(
      new KeyboardEvent(release ? "keyup" : "keydown", { key, code, cancelable: true, ...options }),
    );
  const setActive = (enabled: boolean) => {
    active = enabled;
  };
  return { data, send, setActive, issue, field, keyboard };
}

it("matches Herdr's own enhanced arrow, shifted key and keypad corpus", async () => {
  const { issue, data, send } = session();
  await issue("\x1b[>15u");
  send("ArrowUp", "ArrowUp");
  send("ArrowUp", "ArrowUp", {}, true);
  send("L", "KeyL", { shiftKey: true });
  send("L", "KeyL", { shiftKey: true }, true);
  send("!", "Digit1", { shiftKey: true });
  expect(data.splice(0)).toEqual([
    corpus.get("ghostty_enhanced_up_press"),
    corpus.get("ghostty_enhanced_up_release"),
    corpus.get("kitty_shift_letter"),
    corpus.get("kitty_release_letter"),
    corpus.get("kitty_shift_symbol"),
  ]);
  for (let i = 0; i < 10; i++) {
    send(String(i), "Numpad" + i);
    expect(data.shift()).toEqual(corpus.get("kitty_keypad_" + i));
  }
  for (const [name, key, code] of [
    ["decimal", ".", "Decimal"],
    ["divide", "/", "Divide"],
    ["multiply", "*", "Multiply"],
    ["subtract", "-", "Subtract"],
    ["add", "+", "Add"],
    ["enter", "Enter", "Enter"],
    ["equal", "=", "Equal"],
    ["separator", ",", "Comma"],
  ] as const) {
    send(key, "Numpad" + code);
    expect(data.shift()).toEqual(corpus.get("kitty_keypad_" + name));
  }
});

it("preserves physical Ctrl identity across modifier release and keeps commits out of releases", async () => {
  const { send, issue, data } = session();
  await issue("\x1b[>7u");
  send("и", "KeyB", { ctrlKey: true });
  send("и", "KeyB", { ctrlKey: true, repeat: true });
  send("и", "KeyB", {}, true);
  expect(data.splice(0)).toEqual(["\x1b[1080::98;5u", "\x1b[1080::98;5:2u", "\x1b[1080::98;1:3u"]);
  expect(send("x", "KeyX")).toBe(false);
  await issue("\x1b[<1u\x1b[>31u");
  send("x", "KeyX");
  send("x", "KeyX", { repeat: true });
  send("x", "KeyX", {}, true);
  expect(data).toEqual(["\x1b[120;1:1;120u", "\x1b[120;1:2;120u", "\x1b[120;1:3u"]);
});

it("limits reporting to negotiated keys on the controlling viewer", async () => {
  const { send, issue, data, setActive, field, keyboard } = session();
  const arrow = (up = false) => send("ArrowDown", "ArrowDown", {}, up);
  expect(arrow()).toBe(false);
  await issue("\x1b[>7u\x1b[?u\x1b[>31u\x1b[?u\x1b[<1u\x1b[?u");
  expect(data.splice(0)).toEqual(["\x1b[?7u", "\x1b[?31u", "\x1b[?7u"]);
  expect(arrow()).toBe(true);
  field.dispatchEvent(new Event("blur"));
  expect(arrow(true)).toBe(false);
  setActive(false);
  await issue("\x1b[?u");
  expect(arrow()).toBe(false);
  expect(data.splice(0)).toEqual(["\x1b[1;1:1B"]);
  setActive(true);
  expect(arrow(true)).toBe(false);
  await issue("\x1b[>31u");
  for (const options of [
    { metaKey: true },
    { ctrlKey: true, shiftKey: true },
    { isComposing: true },
    { modifierAltGraph: true },
    { ctrlKey: true, altKey: true },
  ]) {
    expect(send("v", "KeyV", options)).toBe(false);
    expect(send("v", "KeyV", options, true)).toBe(false);
  }
  expect(send("Dead", "KeyQ")).toBe(false);
  expect(send("文音", "KeyA")).toBe(false);
  await issue("\x1b[?1049l\x1b[>123u\x1b[?u");
  expect(arrow()).toBe(false);
  expect(data).toEqual([]);
  keyboard.dispose();
  await issue("\x1b[>7u\x1b[?u");
  expect(data).toEqual([]);
});

it("limits paired reports to Herdr's alternate screen, with no unsolicited keyboard replies", async () => {
  const { send, issue, data, setActive, keyboard } = session(false);
  const b = (up = false) => send("b", "KeyB", { ctrlKey: true }, up);
  await issue("\x1b[>7u\x1b[?u");
  expect(b()).toBe(false);
  await issue("\x1b[?1049h\x1b[>11u\x1b[=31u\x1b[?u");
  expect(b()).toBe(false);
  setActive(false);
  await issue("\x1b[>7u\x1b[?u");
  expect(b()).toBe(false);
  setActive(true);
  expect(b(true)).toBe(false);
  await issue("\x1b[?u");
  expect(data).toEqual([]);
  expect(b()).toBe(true);
  expect(b(true)).toBe(true);
  expect(data.splice(0)).toEqual(["\x1b[98;5u", "\x1b[98;5:3u"]);
  await issue("\x1b[<1u\x1b[>31u\x1b[?u");
  expect(send("1", "Digit1")).toBe(true);
  expect(data.splice(0)).toEqual(["\x1b[49;1:1;49u"]);
  keyboard.reset();
  expect(send("1", "Digit1", {}, true)).toBe(false);
  expect(b()).toBe(false);
  await issue("\x1b[>7u\x1b[?1049l");
  expect(b()).toBe(false);
  expect(data).toEqual([]);
});

it("drops paired releases when the viewer loses control during a chord", async () => {
  const { send, issue, data, setActive } = session(false);
  await issue("\x1b[?1049h\x1b[>7u");
  expect(send("ArrowDown", "ArrowDown")).toBe(true);
  setActive(false);
  expect(send("ArrowDown", "ArrowDown", {}, true)).toBe(false);
  await issue("\x1b[?u");
  setActive(true);
  expect(send("ArrowDown", "ArrowDown", {}, true)).toBe(false);
  expect(data).toEqual(["\x1b[1;1:1B"]);
});
