/** The keys a phone's keyboard doesn't have. */
export type TerminalKey = "escape" | "tab" | "up" | "down" | "left" | "right";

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
  | { type: "input"; data: string }
  | { type: "size"; cols: number; rows: number }
  /** The key that Control was held for was typed. */
  | { type: "controlled" }
  | { type: "text"; text: string };

export interface TerminalPage {
  open(look: TerminalLook): void;
  look(look: TerminalLook): void;
  /** Draws what the shell wrote, in base64. `reset` starts the screen over. */
  write(data: string, reset: boolean): void;
  key(key: TerminalKey): void;
  /** Holds Control for the next key. */
  control(on: boolean): void;
  type(text: string): void;
  paste(text: string): void;
  focus(on: boolean): void;
  /** Asks for everything on the screen and above it. The page answers with "text". */
  read(): void;
}
