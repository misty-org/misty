import * as Y from "yjs";
import { startPage } from "@misty-ui/desktop/page/engine";
import type { RoomCodec } from "@/features/spaces/rooms/useJsonRoom";

export const PAGE_FORMAT = "misty-page";
/** What pages were before; such a file opens as one, and is one from its next save on. */
const OLD_FORMAT = "misty-canvas";

interface PageFile {
  format: typeof PAGE_FORMAT;
  version: 1;
  state: string;
}

function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let at = 0; at < bytes.length; at += 0x8000)
    text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
}

function fromBase64(text: string): Uint8Array {
  const raw = atob(text);
  const bytes = new Uint8Array(raw.length);
  for (let at = 0; at < raw.length; at += 1) bytes[at] = raw.charCodeAt(at);
  return bytes;
}

export const pageMeta = (doc: Y.Doc) => doc.getMap<unknown>("meta");

/** The saved document of a page's file; empty for a page nobody has written in. */
export function readPageFile(text: string): Uint8Array {
  if (!text.trim()) return new Uint8Array();
  const parsed = JSON.parse(text) as { format?: unknown; state?: unknown } | null;
  if (parsed?.format !== PAGE_FORMAT && parsed?.format !== OLD_FORMAT)
    throw new Error("This file isn't a page.");
  return typeof parsed.state === "string" && parsed.state
    ? fromBase64(parsed.state)
    : new Uint8Array();
}

export function loadPage(doc: Y.Doc, text: string) {
  const state = readPageFile(text);
  if (state.length) Y.applyUpdate(doc, state);
  startPage(doc);
}

export function savePage(doc: Y.Doc): string {
  const file: PageFile = {
    format: PAGE_FORMAT,
    version: 1,
    state: toBase64(Y.encodeStateAsUpdate(doc)),
  };
  return `${JSON.stringify(file)}\n`;
}

export const pageCodec: RoomCodec = {
  mime: "application/json",
  load: loadPage,
  save: savePage,
  state: readPageFile,
};
