import type { Held } from "@misty/work/keys/held_keys";

/** The keys a phone's keyboard doesn't have. */
export type TerminalKey =
  "escape" | "tab" | "up" | "down" | "left" | "right" | "home" | "end" | "pageUp" | "pageDown";

export interface TerminalLook {
  dark: boolean;
  /** The app's own colors, by CSS variable. */
  colors: Record<string, string>;
  /** The text's height in points. */
  size: number;
}

/** What the page tells the app. It draws a shell and says what is typed. It has no shell, no files and no network. */
export type TerminalTold =
  | { type: "ready" }
  | { type: "opened" }
  | { type: "failed"; problem: string }
  /** What is typed goes here now, so the keyboard should show. */
  | { type: "typing" }
  | { type: "input"; data: string }
  | { type: "size"; cols: number; rows: number }
  /** A key was typed, so these modifiers are still held. */
  | { type: "held"; held: Held }
  | { type: "text"; text: string };

export interface TerminalPage {
  open(look: TerminalLook): void;
  look(look: TerminalLook): void;
  /** Draws what the shell wrote, in base64. `reset` starts the screen over. */
  write(data: string, reset: boolean): void;
  key(key: TerminalKey): void;
  /** Holds modifiers for the keys that come next, from the bar or the keyboard. */
  hold(held: Held): void;
  type(text: string): void;
  paste(text: string): void;
  focus(on: boolean): void;
  /** Asks for everything on the screen and above it. The page answers with "text". */
  read(): void;
}
