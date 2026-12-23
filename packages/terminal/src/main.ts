import "./page.css";
import type { Terminal } from "@xterm/xterm";
import { visibleScrollback } from "@/features/agents/context-panel/terminal/copy_mode";
import { attachInputBridge } from "@/features/agents/context-panel/terminal/input_bridge";
import { loadTerminalRenderer, observeTerminalSize } from "@/features/agents/context-panel/terminal/terminal_rendering";
import { terminalFontFamily, terminalTheme } from "@/shared/lib/terminal/appearance";
import { loadXterm } from "@/shared/lib/terminal/xterm_loader";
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
let controlled = false;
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

/** What a letter is with Control held: Control and C is 3. */
function withControl(data: string) {
  if (!controlled || !data) return data;
  controlled = false;
  tell({ type: "controlled" });
  const code = data.toUpperCase().charCodeAt(0);
  if (data === " ") return "\0" + data.slice(1);
  return code >= 64 && code < 96 ? String.fromCharCode(code - 64) + data.slice(1) : data;
}
const send = (data: string) => tell({ type: "input", data: withControl(data) });

/** A finger moves the screen as a wheel does, so programs that scroll themselves get it too. */
function scrollWithFinger(screen: HTMLElement) {
  let y = 0;
  let speed = 0;
  let at = 0;
  let coasting = 0;
  let moved = false;
  const wheel = (distance: number) =>
    screen.dispatchEvent(new WheelEvent("wheel", { deltaY: distance, deltaMode: 0, bubbles: true, cancelable: true }));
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
      if (!moved) return term?.focus();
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

const arrows: Partial<Record<TerminalKey, string>> = { up: "A", down: "B", right: "C", left: "D" };

web.misty = {
  open: (first) =>
    void open(first).catch((problem: unknown) =>
      tell({ type: "failed", problem: problem instanceof Error ? problem.message : "The terminal couldn't be shown." }),
    ),
  look,
  write,
  key(key) {
    if (!term) return;
    const arrow = arrows[key];
    const cursor = term.modes.applicationCursorKeysMode ? "\x1bO" : "\x1b[";
    send(arrow ? cursor + arrow : key === "tab" ? "\t" : "\x1b");
  },
  control(on) {
    controlled = on;
    // A letter comes next.
    if (on) term?.focus();
  },
  type: send,
  paste: (text) => term?.paste(text),
  focus: (on) => (on ? term?.focus() : term?.blur()),
  read: () => tell({ type: "text", text: term ? visibleScrollback(term.buffer.active) : "" }),
};
tell({ type: "ready" });
