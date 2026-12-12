import * as Y from "yjs";
import type { RoomCodec } from "@/features/spaces/rooms/use_json_room";

export const CANVAS_FORMAT = "misty-canvas";

interface CanvasFile {
  format: typeof CANVAS_FORMAT;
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

export const canvasMeta = (doc: Y.Doc) => doc.getMap<unknown>("meta");

export function startCanvas(doc: Y.Doc) {
  const meta = canvasMeta(doc);
  if (!meta.has("icon")) meta.set("icon", "file-text");
  if (!meta.has("tone")) meta.set("tone", "gray");
  if (!meta.has("title")) meta.set("title", "");
  const content = doc.getXmlFragment("content");
  if (content.length === 0) content.insert(0, [new Y.XmlElement("paragraph")]);
}

export function readCanvasFile(text: string): CanvasFile | null {
  if (!text.trim()) return null;
  const parsed = JSON.parse(text) as Partial<CanvasFile>;
  if (parsed.format !== CANVAS_FORMAT) throw new Error("This file isn't a canvas.");
  return {
    format: CANVAS_FORMAT,
    version: 1,
    state: typeof parsed.state === "string" ? parsed.state : "",
  };
}

export function loadCanvas(doc: Y.Doc, text: string) {
  const file = readCanvasFile(text);
  if (file?.state) Y.applyUpdate(doc, fromBase64(file.state));
  startCanvas(doc);
}

export function saveCanvas(doc: Y.Doc): string {
  const file: CanvasFile = {
    format: CANVAS_FORMAT,
    version: 1,
    state: toBase64(Y.encodeStateAsUpdate(doc)),
  };
  return `${JSON.stringify(file)}\n`;
}

export const canvasCodec: RoomCodec = {
  mime: "application/json",
  load: loadCanvas,
  save: saveCanvas,
};

const ROOTS = ["meta", "comments", "databases", "boards", "sheets", "people", "icons"] as const;

const copyValue = (value: unknown) => (value instanceof Y.AbstractType ? value.clone() : value);

export function restoreCanvas(live: Y.Doc, text: string) {
  const version = new Y.Doc();
  loadCanvas(version, text);
  live.transact(() => {
    const content = live.getXmlFragment("content");
    content.delete(0, content.length);
    const from = version.getXmlFragment("content");
    content.insert(0, from.toArray().map((node) => node.clone()) as (Y.XmlElement | Y.XmlText)[]);
    for (const name of ROOTS) {
      const target = live.getMap<unknown>(name);
      const source = version.getMap<unknown>(name);
      if (name === "comments") {
        source.forEach((value, key) => {
          if (!target.has(key)) target.set(key, copyValue(value));
        });
        continue;
      }
      for (const key of [...target.keys()]) if (!source.has(key)) target.delete(key);
      source.forEach((value, key) => target.set(key, copyValue(value)));
    }
  });
  version.destroy();
}
