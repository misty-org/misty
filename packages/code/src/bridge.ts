import type { Held } from "@misty/work/keys/held_keys";
import type { EditorAiQuestion, OpenRouterCompleteResponse } from "@misty/work/project/editor_ai";
import type { LspLanguage } from "@misty/work/project/editor_lsp_types";
import type { CodeFileEdit, CodePlace } from "@misty/work/project/lsp_replies";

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

/** The language server that helps with this file, on the computer with the project. */
export interface CodeHelp {
  root: string;
  relative: string;
  language: LspLanguage;
}

/** An agent's edits in this file that nobody has decided about. */
export interface CodeReview {
  /** Counts the comparisons, so that a late answer about an older one is told apart. */
  turn: number;
  original: string;
  /** The agent made this file, so it is kept or undone as one. */
  whole: boolean;
}

export interface CodeSelection {
  startLine: number;
  endLine: number;
  text: string;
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
  /** A key was typed, so these modifiers are still held. */
  | { type: "held"; held: Held }
  /** A shortcut for something only the app can do. */
  | { type: "asked"; to: "save" | "find" | "paste" | "rewrite" | "ask" | "open" | "search" }
  | { type: "copied"; text: string }
  /** Messages for the language server. The page waits for `delivered`. */
  | { type: "help"; id: number; messages: string[] }
  | { type: "places"; of: "definition" | "references"; places: CodePlace[] }
  | { type: "described"; text: string }
  | { type: "renaming"; name: string }
  | { type: "renamed"; name: string; files: CodeFileEdit[] }
  | { type: "formatted"; changed: boolean }
  | { type: "selected"; selection: CodeSelection; for: "rewrite" | "ask" }
  /** Something the person asked for didn't work. */
  | { type: "trouble"; problem: string }
  /** The person kept, undid or typed something while edits are up for review. */
  | { type: "reviewed"; of: number; base: string; text: string; changes: number }
  | { type: "undone"; before: string; after: string }
  /** A question for the model. The page waits for `answered`. */
  | { type: "question"; id: number; question: EditorAiQuestion }
  /** Nobody waits for that answer anymore. */
  | { type: "dropped"; id: number }
  | { type: "rewritten"; before: string; after: string }
  | { type: "rewriteFailed"; problem: string };

export type CodeAction = "definition" | "references" | "describe" | "rename" | "format";

export interface CodePage {
  open(opening: CodeOpening): void;
  look(dark: boolean, colors: Record<string, string>, size: number): void;
  wrap(on: boolean): void;
  /** Shows or hides the phone's keyboard while editing. */
  focus(on: boolean): void;
  /** Turns editing on or off. */
  edit(on: boolean): void;
  undo(): void;
  redo(): void;
  indent(less: boolean): void;
  /** Holds modifiers for the keys that come next, from the bar or the keyboard. */
  hold(held: Held): void;
  /** Presses a key by its name in the browser, such as "ArrowUp", with what is held. */
  key(name: string): void;
  paste(text: string): void;
  /** Types at the caret, around what is selected when it is a pair. */
  type(text: string): void;
  /** The file changed elsewhere from `before` to `text`. What was typed here meanwhile stays. */
  take(turn: number, before: string, text: string): void;
  /** Asks what the file says now, without waiting for typing to pause. */
  tell(asked: number): void;
  show(line: number, column?: number): void;
  find(words: string): void;
  step(direction: "next" | "prev"): void;
  /** Begins with a language server that runs, or ends with it. */
  help(help: CodeHelp | null): void;
  /** What the language server said. */
  heard(messages: string[]): void;
  delivered(id: number, problem: string | null): void;
  /** The file was saved, which is when some servers look for problems. */
  saved(): void;
  act(action: CodeAction): void;
  /** Goes on with the name that "renaming" was about. */
  rename(name: string): void;
  review(review: CodeReview | null): void;
  stepReview(direction: "next" | "prev"): void;
  /** Tells what is selected, or the line the caret is on. */
  selected(what: "rewrite" | "ask"): void;
  rewrite(instruction: string, model: string, filePath: string): void;
  stopRewriting(): void;
  /** Suggests code while typing, with this model. */
  suggest(suggest: { filePath: string; model: string } | null): void;
  answered(id: number, answer: OpenRouterCompleteResponse | null, problem: string | null): void;
}
