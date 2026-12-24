import "./page.css";
import type { Terminal } from "@xterm/xterm";
import { visibleScrollback } from "@/features/agents/context-panel/terminal/copy_mode";
import { attachInputBridge } from "@/features/agents/context-panel/terminal/input_bridge";
import {
  loadTerminalRenderer,
  observeTerminalSize,
} from "@/features/agents/context-panel/terminal/terminal_rendering";
import { terminalFontFamily, terminalTheme } from "@/shared/lib/terminal/appearance";
import { loadXterm } from "@/shared/lib/terminal/xterm_loader";
import { afterKey, type Held } from "@misty/work/keys/held_keys";
import { sendWhileComposing } from "./composing";
import type { TerminalKey, TerminalLook, TerminalPage, TerminalTold } from "./bridge";

const web = window as typeof window & {
  ReactNativeWebView?: { postMessage(message: string): void };
  misty: TerminalPage;
};
const tell = (told: TerminalTold) => web.ReactNativeWebView?.postMessage(JSON.stringify(told));
const page = document.documentElement;
const host = document.getElementById("root")!;

let term: Terminal | undefined;
let refit = () => {};
let held: Held = {};
const early: [string, boolean][] = [];

function look({ dark, colors, size }: TerminalLook) {
  page.dataset.theme = dark ? "dark" : "light";
  page.style.colorScheme = dark ? "dark" : "light";
  for (const [name, value] of Object.entries(colors)) page.style.setProperty(name, value);
  if (!term) return;
  term.options.theme = terminalTheme("panel");
  if (term.options.fontSize !== size) term.options.fontSize = size;
  refit();
}

function letGo() {
  const next = afterKey(held);
  if (Object.keys(next).length === Object.keys(held).length) return;
  held = next;
  tell({ type: "held", held });
}

function takeTyping() {
  term?.focus();
  tell({ type: "typing" });
}

/** What Control makes of a letter: Control and C is 3. */
function controlled(letter: string) {
  if (letter === " ") return "\0";
  if (letter === "?") return "\x7f";
  if (letter === "\x7f") return "\b";
  const code = letter.toUpperCase().charCodeAt(0);
  return code >= 64 && code < 96 ? String.fromCharCode(code - 64) : letter;
}

/** One typed key with what is held. Anything longer is a program's answer or a paste, and stays as it is. */
function withHeld(data: string) {
  if (data.length !== 1 || !Object.keys(held).length) return data;
  const { ctrl, alt, shift } = held;
  letGo();
  let typed = shift ? data.toUpperCase() : data;
  if (ctrl) typed = controlled(typed);
  return alt ? `\x1b${typed}` : typed;
}
const send = (data: string) => tell({ type: "input", data: withHeld(data) });

/** A finger moves the screen as a wheel does, so programs that scroll themselves get it too. */
function scrollWithFinger(screen: HTMLElement) {
  let y = 0;
  let speed = 0;
  let at = 0;
  let coasting = 0;
  let moved = false;
  const wheel = (distance: number) =>
    screen.dispatchEvent(
      new WheelEvent("wheel", { deltaY: distance, deltaMode: 0, bubbles: true, cancelable: true }),
    );
  const coast = () => {
    speed *= 0.95;
    if (Math.abs(speed) < 0.5) return;
    wheel(speed);
    coasting = requestAnimationFrame(coast);
  };
  host.addEventListener(
    "touchstart",
    (event) => {
      cancelAnimationFrame(coasting);
      y = event.touches[0]?.clientY ?? 0;
      at = event.timeStamp;
      speed = 0;
      moved = false;
    },
    { capture: true, passive: true },
  );
  host.addEventListener(
    "touchmove",
    (event) => {
      const next = event.touches[0]?.clientY ?? y;
      if (!moved && Math.abs(next - y) < 6) return;
      moved = true;
      event.preventDefault();
      event.stopPropagation();
      speed = ((y - next) / Math.max(1, event.timeStamp - at)) * 16;
      wheel(y - next);
      y = next;
      at = event.timeStamp;
    },
    { capture: true, passive: false },
  );
  host.addEventListener(
    "touchend",
    (event) => {
      // A tap brings up the keyboard. Its mouse events are still sent, for programs that take them.
      if (!moved) return takeTyping();
      event.preventDefault();
      coast();
    },
    { capture: true },
  );
}

async function open(first: TerminalLook) {
  if (term) return;
  look(first);
  const { Terminal, FitAddon, WebglAddon, enableUnicode } = await loadXterm();
  term = new Terminal({
    fontFamily: terminalFontFamily(),
    fontSize: first.size,
    cursorBlink: true,
    cursorStyle: "bar",
    cursorWidth: 2,
    scrollback: 5000,
    allowProposedApi: true,
    theme: terminalTheme("panel"),
  });
  const shown = term;
  const fit = new FitAddon();
  shown.loadAddon(fit);
  shown.open(host);
  enableUnicode(shown);
  loadTerminalRenderer(shown, WebglAddon);
  let last = "";
  refit = () => {
    try {
      fit.fit();
    } catch {
      return;
    }
    const size = `${shown.cols} ${shown.rows}`;
    if (size !== last) tell({ type: "size", cols: shown.cols, rows: shown.rows });
    last = size;
  };
  attachInputBridge(shown, send);
  if (navigator.userAgent.includes("Android"))
    sendWhileComposing(host, (data) => {
      // A letter typed with Control isn't part of a word.
      const alone = Object.keys(held).length > 0;
      shown.input(data);
      return alone;
    });
  scrollWithFinger(shown.element?.querySelector(".xterm-screen") ?? host);
  observeTerminalSize(host, () => requestAnimationFrame(refit));
  refit();
  for (const [data, reset] of early.splice(0)) write(data, reset);
  tell({ type: "opened" });
}

function write(data: string, reset: boolean) {
  if (!term) return void early.push([data, reset]);
  if (reset) term.reset();
  term.write(Uint8Array.from(atob(data), (letter) => letter.charCodeAt(0)));
}

/** How each key ends, for the keys that programs are told of in a sequence. */
const letters: Partial<Record<TerminalKey, string>> = {
  up: "A",
  down: "B",
  right: "C",
  left: "D",
  end: "F",
  home: "H",
};
const numbers: Partial<Record<TerminalKey, number>> = { pageUp: 5, pageDown: 6 };

function sequence(key: TerminalKey, cursor: string) {
  const { ctrl, alt, shift } = held;
  const change = 1 + (shift ? 1 : 0) + (alt ? 2 : 0) + (ctrl ? 4 : 0);
  const letter = letters[key];
  if (letter) return change > 1 ? `\x1b[1;${change}${letter}` : cursor + letter;
  if (numbers[key]) return `\x1b[${numbers[key]}${change > 1 ? `;${change}` : ""}~`;
  if (key === "tab") return shift ? "\x1b[Z" : "\t";
  return alt ? "\x1b\x1b" : "\x1b";
}

web.misty = {
  open: (first) =>
    void open(first).catch((problem: unknown) =>
      tell({
        type: "failed",
        problem: problem instanceof Error ? problem.message : "The terminal couldn't be shown.",
      }),
    ),
  look,
  write,
  key(key) {
    if (!term) return;
    const data = sequence(key, term.modes.applicationCursorKeysMode ? "\x1bO" : "\x1b[");
    letGo();
    tell({ type: "input", data });
  },
  hold(next) {
    held = next;
    // A letter comes next.
    if (Object.keys(next).length) takeTyping();
  },
  type: send,
  paste: (text) => term?.paste(text),
  focus: (on) => (on ? takeTyping() : term?.blur()),
  read: () => tell({ type: "text", text: term ? visibleScrollback(term.buffer.active) : "" }),
};
tell({ type: "ready" });
