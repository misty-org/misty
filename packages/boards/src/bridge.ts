import type { FileKind } from "@misty/work/files/file_kinds";
import type { RoomPerson } from "@misty/work/realtime/room_people";

/** What can be made from inside a page. */
export type NewKind = "page" | "docs" | "sheets" | "slides" | "whiteboard";

/** What the app opens the page with. */
export interface Opening {
  kind: "page" | "whiteboard";
  text: string;
  id: string;
  name: string;
  editable: boolean;
  /** Others can have it open too, so it is edited together in its live room. */
  live: boolean;
  dark: boolean;
  /** The app's own colors, by CSS variable. */
  colors: Record<string, string>;
  me: Person;
  people: Person[];
  /** The page's emoji. */
  icon?: string;
  /** Whether it is a notebook, which shows the pages in it. */
  notebook?: boolean;
  library: Listed[];
}

/** Something in the Space's Library that this person can open. */
export interface Listed {
  id: string;
  title: string;
  kind: FileKind;
  icon?: string;
  /** The notebook it is in. */
  notebookId?: string;
  /** In a notebook that others see, only this person sees it. */
  onlyYou?: boolean;
}

export interface Person {
  id: string;
  name: string;
  color: string;
}

export interface Saved {
  id: string;
  name: string;
}

/** What the page tells the app. */
export type Told =
  | { type: "ready" }
  | { type: "opened" }
  | { type: "failed"; problem: string }
  /** Whether something may have changed that isn't sent yet. */
  | { type: "unsent"; on: boolean }
  | { type: "changed"; text: string }
  /** Everything is sent, after `done`. */
  | { type: "done" }
  | { type: "title"; title: string }
  | { type: "history"; canUndo: boolean; canRedo: boolean }
  | { type: "writing"; on: boolean }
  | { type: "link"; url: string }
  | { type: "file"; id: string }
  | { type: "icon"; icon: string }
  | { type: "make"; ask: number; kind: NewKind }
  | { type: "keep"; ask: number; name: string; data: string }
  | { type: "asset"; ask: number; id: string }
  /** It is in its live room now, or it isn't, and whether this person may change it there. */
  | { type: "live"; on: boolean; editable: boolean }
  | { type: "people"; people: RoomPerson[] }
  /** Something about the room that a person has to know. */
  | { type: "notice"; text: string }
  /** The page has no network, so the app holds its socket. */
  | { type: "room"; room: number; act: "join"; url?: string }
  | { type: "room"; room: number; act: "frame"; data: string }
  | { type: "room"; room: number; act: "text"; message: Record<string, unknown> }
  | { type: "room"; room: number; act: "leave" };

/** What the app passes on from a room's socket. */
export type RoomHeard =
  | { type: "opened"; message: Record<string, unknown> }
  | { type: "text"; message: Record<string, unknown> }
  | { type: "frame"; data: string }
  | { type: "closed"; code: number; reason: string };

/** What the app can do to the open board. */
export interface Board {
  /** The Library changed. */
  library?(library: Listed[], icon?: string): void;
  undo?(): void;
  redo?(): void;
  /** Sends a change that is still waiting. */
  send(): void;
}

declare global {
  interface Window {
    ReactNativeWebView?: { postMessage(message: string): void };
    misty: {
      open(opening: Opening): void | Promise<void>;
      look(dark: boolean, colors: Record<string, string>): void;
      library(library: Listed[], icon?: string): void;
      answer(ask: number, value: unknown): void;
      room(room: number, heard: RoomHeard): void;
      undo(): void;
      redo(): void;
      /** Ends writing and sends what is left. The page answers with "done". */
      done(): void;
    };
  }
}

export const tell = (told: Told) => window.ReactNativeWebView?.postMessage(JSON.stringify(told));

const waiting = new Map<number, (value: unknown) => void>();
let asked = 0;

function ask<Answer>(told: (ask: number) => Told): Promise<Answer> {
  const id = ++asked;
  return new Promise((resolve) => {
    waiting.set(id, resolve as (value: unknown) => void);
    tell(told(id));
  });
}

export function answer(id: number, value: unknown) {
  waiting.get(id)?.(value);
  waiting.delete(id);
}

/** Puts a file in the Space's Library, and returns what it is there. */
export async function keepFile(file: File): Promise<Saved> {
  const data = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).replace(/^[^,]*,/, ""));
    reader.onerror = () => reject(new Error("This file couldn't be read."));
    reader.readAsDataURL(file);
  });
  const saved = await ask<Saved | null>((id) => ({ type: "keep", ask: id, name: file.name, data }));
  if (!saved) throw new Error("This file couldn't be added.");
  return saved;
}

/** Makes something new next to this page and answers with its ID. */
export const makeNew = (kind: NewKind) => ask<string | null>((id) => ({ type: "make", ask: id, kind }));

/** A Library file's contents as a data address, or nothing when it isn't on this phone. */
export const readAsset = (id: string) => ask<string | null>((at) => ({ type: "asset", ask: at, id }));

/** Sends the contents soon after they last changed, and no later than a second after the first change. */
export function makeSaver(read: () => string) {
  let timer = 0;
  let since = 0;
  let last = "";
  const send = () => {
    window.clearTimeout(timer);
    timer = 0;
    since = 0;
    const text = read();
    if (text === last) return tell({ type: "unsent", on: false });
    last = text;
    tell({ type: "changed", text });
  };
  return {
    /** The contents as they were opened, which are not worth saving again. */
    start: () => void (last = read()),
    changed() {
      const now = Date.now();
      if (!since) tell({ type: "unsent", on: true });
      since ||= now;
      window.clearTimeout(timer);
      timer = window.setTimeout(send, Math.max(0, Math.min(200, since + 1000 - now)));
    },
    flush: () => void (timer && send()),
  };
}
