// Keyboard protocol encoding for terminal_modes.rs, input/{parse,model}.rs and
// client/shell/input.rs. The TUI negotiates flags 7 (normal) and
// 31 (prefix / all keys) and routes each release to its original pane.
import type { Terminal } from "@xterm/xterm";

const disambiguate = 1;
const events = 2;
const alternate = 4;
const reportAll = 8;
const associatedText = 16;
const known = disambiguate | events | alternate | reportAll | associatedText;

const cursor = new Map(
  Object.entries({
    ArrowUp: "A",
    ArrowDown: "B",
    ArrowRight: "C",
    ArrowLeft: "D",
    Home: "H",
    End: "F",
    F1: "P",
    F2: "Q",
    F4: "S",
  }),
);
const tilde = new Map(
  Object.entries({
    Insert: 2,
    Delete: 3,
    PageUp: 5,
    PageDown: 6,
    F3: 13,
    F5: 15,
    F6: 17,
    F7: 18,
    F8: 19,
    F9: 20,
    F10: 21,
    F11: 23,
    F12: 24,
  }),
);
const basic = new Map(Object.entries({ Escape: 27, Backspace: 127, Tab: 9, Enter: 13 }));
const pad = new Map(
  Object.entries({
    NumpadDecimal: 57409,
    NumpadDivide: 57410,
    NumpadMultiply: 57411,
    NumpadSubtract: 57412,
    NumpadAdd: 57413,
    NumpadEnter: 57414,
    NumpadEqual: 57415,
    NumpadComma: 57416,
  }),
);
const padNavigation = new Map(
  Object.entries({
    ArrowLeft: 57417,
    ArrowRight: 57418,
    ArrowUp: 57419,
    ArrowDown: 57420,
    PageUp: 57421,
    PageDown: 57422,
    Home: 57423,
    End: 57424,
    Insert: 57425,
    Delete: 57426,
    Clear: 57427,
  }),
);

type Key = { key: string; final?: string; text?: number };
const keyId = (event: KeyboardEvent) => event.code || event.key;
const modifier = (event: KeyboardEvent) =>
  1 + Number(event.shiftKey) + 2 * Number(event.altKey) + 4 * Number(event.ctrlKey);

function keypad(event: KeyboardEvent) {
  if (!event.code.startsWith("Numpad")) return;
  const navigation = padNavigation.get(event.key);
  if (navigation) return navigation;
  if (/^Numpad[0-9]$/.test(event.code)) return 57399 + Number(event.code.at(-1));
  return pad.get(event.code);
}

function character(event: KeyboardEvent, flags: number): Key | undefined {
  const { key, code, shiftKey, ctrlKey, altKey } = event;
  // Committed IME text, compose sequences and browser control keys stay
  // with xterm. Never try to turn a multi-codepoint string into keystrokes.
  if (!/^[^\p{Cc}\p{Cs}\p{Cf}]$/u.test(key)) return;
  const lower = key.toLowerCase();
  if ([...lower].length !== 1) return;
  const symbol = key.codePointAt(0)!;
  let base = lower.codePointAt(0)!;
  if (shiftKey) {
    const shifted = '~!@#$%^&*()_+{}|:"<>?';
    const index = shifted.indexOf(key);
    if (index >= 0) base = "\x601234567890-=[]\\;',./".charCodeAt(index);
  }
  const physical = /^Key[A-Z]$/.test(code) ? code.toLowerCase().charCodeAt(3) : undefined;
  let value = String(base);
  if (flags & alternate) {
    const shifted = shiftKey && base !== symbol ? String(symbol) : "";
    if (physical && physical !== base) value += ":" + shifted + ":" + physical;
    else if (shifted) value += ":" + shifted;
  }
  return { key: value, text: ctrlKey || altKey ? undefined : symbol };
}

function keyFor(event: KeyboardEvent, flags: number): Key | undefined {
  const { key, ctrlKey, shiftKey } = event;
  if (!(flags & (disambiguate | reportAll | events))) return;
  if (
    (key === "Insert" && (shiftKey || ctrlKey)) ||
    (ctrlKey && shiftKey && (/^[cv]$/i.test(key) || /^Key[CV]$/.test(event.code)))
  )
    return;
  const number = keypad(event);
  if (number) return { key: String(number) };
  const letter = cursor.get(key);
  if (letter) return { key: "1", final: letter };
  const special = tilde.get(key);
  if (special) return { key: String(special), final: "~" };
  if (/^F(1[3-9]|2[0-4])$/.test(key)) return { key: String(57363 + Number(key.slice(1))) };
  const simple = basic.get(key);
  if (simple) {
    // Ordinary Enter/Tab/Backspace still generate text in flags 7.
    if (key !== "Escape" && !(flags & reportAll) && modifier(event) === 1) return;
    return { key: String(simple) };
  }
  if (flags & reportAll || ctrlKey || event.altKey) return character(event, flags);
}

function encode(key: Key, mods: number, kind: 1 | 2 | 3, flags: number) {
  const event = flags & events && (kind !== 1 || key.final || key.text) ? ":" + kind : "";
  const text =
    kind !== 3 && key.text && flags & reportAll && flags & associatedText ? ";" + key.text : "";
  return "\x1b[" + key.key + ";" + mods + event + text + (key.final ?? "u");
}

/** Install only on a Herdr viewport. Never listen on the window or send
 * key reports from an inactive mirror. A paired snapshot can restore
 * Herdr's keyboard mode, but cannot solicit terminal query replies. */
export function tuiKeyboard(term: Terminal, active: () => boolean, local = true) {
  const held = new Map<string, { key: Key; flags: number; literal: boolean }>();
  const remember = (id: string, key: Key, literal = false) => {
    if (held.size >= 64 && !held.has(id)) forget();
    held.set(id, { key, flags, literal });
  };
  const stack: number[] = [];
  let flags = 0;
  const forget = () => held.clear();
  const reset = () => {
    flags = 0;
    stack.length = 0;
    forget();
    return false;
  };
  const valid = (value: unknown): value is number =>
    typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= known;
  const mode = (prefix: string, apply: (n: number, method: number) => void) =>
    term.parser.registerCsiHandler({ prefix, final: "u" }, (params) => {
      const [n = 0, method = 1] = params;
      if (valid(n) && typeof method === "number" && params.length <= (prefix === "=" ? 2 : 1))
        apply(n, method);
      return true;
    });
  const listeners = [
    // In flags 7 xterm owns printable text and repeats. Its onKey signal
    // identifies an actual key that produced that text, unlike onData
    // which also includes IME commits, paste and device replies.
    term.onKey(({ key, domEvent: event }) => {
      if (
        !local ||
        !(flags & events) ||
        flags & reportAll ||
        !active() ||
        !event.code ||
        event.code === "Unidentified" ||
        event.ctrlKey ||
        event.altKey ||
        event.metaKey ||
        event.isComposing ||
        event.keyCode === 229 ||
        event.getModifierState("AltGraph") ||
        key !== event.key
      )
        return;
      const literal = character(event, flags);
      if (literal) remember(event.code, literal, true);
    }),
    mode(">", (n) => {
      if (!local && (term.buffer.active.type !== "alternate" || (n !== 7 && n !== 31))) return;
      if (stack.length === 32) stack.shift();
      stack.push(flags);
      flags = n;
    }),
    mode("<", (n) => {
      for (let i = 0; i < (n || 1); i++) flags = stack.pop() ?? 0;
    }),
    mode("=", (n, method) => {
      if (!local) return;
      if (method === 1) flags = n;
      if (method === 2) flags |= n;
      if (method === 3) flags &= ~n;
    }),
    mode("?", (n) => {
      // Only the numeric, already-requested flags. No terminal fingerprint,
      // text or clipboard data is included in the response.
      if (local && !n && flags && active()) term.input("\x1b[?" + flags + "u", false);
    }),
    term.parser.registerEscHandler({ final: "c" }, reset),
    ...["h", "l"].map((final) =>
      term.parser.registerCsiHandler({ prefix: "?", final }, (params) => {
        if (params.includes(1049) || params.includes(1047)) reset();
        return false;
      }),
    ),
  ];
  term.textarea?.addEventListener("blur", forget);
  return {
    reset,
    forget,
    handle(event: KeyboardEvent): boolean {
      const id = keyId(event);
      const last = held.get(id);
      const release = event.type === "keyup";
      if (release) held.delete(id);
      if (!active() || (!local && term.buffer.active.type !== "alternate")) {
        forget();
        return false;
      }
      if (
        event.defaultPrevented ||
        event.isComposing ||
        event.keyCode === 229 ||
        event.metaKey ||
        event.getModifierState("AltGraph") ||
        (event.altKey && event.ctrlKey)
      )
        return false;
      if (release) {
        if (!last || !(flags & events)) return false;
        // Shift may have been released before the key. Herdr's
        // take_release_lease matches a text press to the current character.
        const key = last.literal ? character(event, last.flags) : last.key;
        if (!key) return false;
        term.input(encode(key, modifier(event), 3, last.flags), true);
        if (last.literal) return false;
      } else {
        if (event.type !== "keydown" || !flags) return false;
        if (event.repeat && last?.literal) return false;
        const key = event.repeat && last ? last.key : keyFor(event, flags);
        if (!key) return false;
        if (flags & events) remember(id, key);
        term.input(encode(key, modifier(event), event.repeat && last ? 2 : 1, flags), true);
      }
      event.preventDefault();
      event.stopPropagation();
      return true;
    },
    dispose() {
      reset();
      term.textarea?.removeEventListener("blur", forget);
      for (const listener of listeners) listener.dispose();
    },
  };
}
