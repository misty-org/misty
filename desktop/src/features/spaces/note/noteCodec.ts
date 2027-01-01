import * as Y from "yjs";
import { startNote } from "@features/spaces/note/noteEngine";
import type { RoomCodec } from "@features/spaces/rooms/useJsonRoom";

/** As saved in the file, which the server and the agents' program read too. */
export const NOTE_FORMAT = "misty-page";

interface NoteFile {
  format: typeof NOTE_FORMAT;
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

export const noteMeta = (doc: Y.Doc) => doc.getMap<unknown>("meta");

/** The saved document of a note's file; empty for a note nobody has written in. */
export function readNoteFile(text: string): Uint8Array {
  if (!text.trim()) return new Uint8Array();
  const parsed = JSON.parse(text) as { format?: unknown; state?: unknown } | null;
  if (parsed?.format !== NOTE_FORMAT) throw new Error("This file isn't a note.");
  return typeof parsed.state === "string" && parsed.state
    ? fromBase64(parsed.state)
    : new Uint8Array();
}

export function loadNote(doc: Y.Doc, text: string) {
  const state = readNoteFile(text);
  if (state.length) Y.applyUpdate(doc, state);
  startNote(doc);
}

export function saveNote(doc: Y.Doc): string {
  const file: NoteFile = {
    format: NOTE_FORMAT,
    version: 1,
    state: toBase64(Y.encodeStateAsUpdate(doc)),
  };
  return `${JSON.stringify(file)}\n`;
}

export const noteCodec: RoomCodec = {
  mime: "application/json",
  load: loadNote,
  save: saveNote,
  state: readNoteFile,
};
