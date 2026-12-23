import type { TextEdit } from "@misty/work/files/workspace_files";

/** What the app opens the page with. */
export interface CodeOpening {
  name: string;
  text: string;
  /** Changes that were never saved, from before iOS ended the page. */
  draft?: string;
  /** A line to bring into view, from 1. */
  line?: number;
  dark: boolean;
  /** The app's own colors, by CSS variable. */
  colors: Record<string, string>;
  /** The text's height in points, which follows the phone's text size. */
  size: number;
}

/** What the page tells the app. */
export type CodeTold =
  | { type: "ready" }
  | { type: "opened" }
  | { type: "failed"; problem: string }
  | { type: "changed"; dirty: boolean; canUndo: boolean; canRedo: boolean }
  /** What changed since the text was last saved, and the text now. */
  | { type: "edits"; edits: TextEdit[]; text: string }
  /** The unsaved text, once typing pauses. */
  | { type: "draft"; text: string }
  | { type: "found"; at: number; of: number; more: boolean };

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
  /** Shows other text, which counts as saved. */
  replace(text: string): void;
  /** Asks for the edits. The page answers with "edits" and waits for `saved`. */
  save(): void;
  saved(done: boolean): void;
  find(words: string): void;
  step(direction: "next" | "prev"): void;
}
