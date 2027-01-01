/** What the app opens the page with. */
export interface CodeOpening {
  name: string;
  /** What the file says now, with everything that isn't saved yet. */
  text: string;
  /** Counts the texts from the app, which the page names in what it sends back. */
  turn: number;
  /** A line to bring into view, from 1. */
  line?: number;
  dark: boolean;
  /** The app's own colors, by CSS variable. */
  colors: Record<string, string>;
  /** The text's height in points, which follows the phone's text size. */
  size: number;
  /** Long lines go on below instead of off the side. */
  wrap: boolean;
}

/** What the page tells the app. */
export type CodeTold =
  | { type: "ready" }
  | { type: "opened" }
  | { type: "failed"; problem: string }
  | { type: "changed"; canUndo: boolean; canRedo: boolean }
  /** What the file says now. `of` is the app's own text that it goes on from. */
  | { type: "text"; text: string; of: number; asked?: number }
  /** What was typed and what the app brought are in the same place. */
  | { type: "met"; text: string; of: number }
  /** What is typed goes here now, so the keyboard should show. */
  | { type: "typing" }
  | { type: "found"; at: number; of: number; more: boolean }
  /** A shortcut on a real keyboard for something only the app can do. */
  | { type: "asked"; to: "save" | "find" };

export interface CodePage {
  open(opening: CodeOpening): void;
  look(dark: boolean, colors: Record<string, string>, size: number): void;
  /** Turns editing on or off. */
  edit(on: boolean): void;
  undo(): void;
  redo(): void;
  indent(less: boolean): void;
  /** Types at the caret, around what is selected when it is a pair. */
  type(text: string): void;
  /** The file changed elsewhere from `before` to `text`. What was typed here meanwhile stays. */
  take(turn: number, before: string, text: string): void;
  /** Asks what the file says now, without waiting for typing to pause. */
  tell(asked: number): void;
  find(words: string): void;
  step(direction: "next" | "prev"): void;
}
