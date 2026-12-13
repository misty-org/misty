import { createPort } from "@/shared/lib/seams";
import * as Y from "yjs";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { onArtifactChange } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomOf } from "@/features/spaces/rooms/room_kinds";
import { readCanvasFile } from "./canvas_codec";
import { indexCanvasStateJs } from "./canvas_index_js";

export const canvasLinksIndexerPort = createPort<(state: Uint8Array) => Promise<CanvasIndexEntry>>(
  "canvasLinksIndexer",
);

export type CanvasLinkKind = "link" | "embed" | "relation";

export interface CanvasEdge {
  srcBlock: string;
  dstFile: string;
  dstBlock: string;
  dstRow: string;
  kind: CanvasLinkKind;
}

export interface CanvasTarget {
  id: string;
  kind: string;
  text: string;
  level?: number;
  db?: string;
}

export interface CanvasBlockText {
  parts: [string, string | null][];
  section: string;
}

export interface CanvasSearchBlock {
  id?: string;
  type: string;
  path: string[];
  text: string;
}

export interface CanvasIndexEntry {
  title: string;
  aliases: string[];
  edges: CanvasEdge[];
  targets: CanvasTarget[];
  lines: string[];
  blocks: Record<string, CanvasBlockText>;
  search: {
    blocks: CanvasSearchBlock[];
    databases: { id: string; title: string; rows: { id: string; text: string }[] }[];
    boards: { id: string; text: string[] }[];
  };
}

export interface IndexedCanvas {
  artifact: Artifact;
  entry: CanvasIndexEntry | null;
}

const MOST_AT_ONCE = 4;

const lists = new Map<string, Promise<Artifact[]>>();
const entries = new Map<string, Promise<CanvasIndexEntry | null>>();
const live = new WeakMap<
  Y.Doc,
  { dirty: boolean; entry: Promise<CanvasIndexEntry | null> | null }
>();
let running = 0;
const waiting: (() => void)[] = [];
let listening = false;

export const isCanvasArtifact = (artifact: Pick<Artifact, "name">) => roomOf(artifact) === "canvas";

const entryKey = (artifact: Artifact) =>
  `${artifact.space_id}:${artifact.id}:${artifact.current_version}`;

function fromBase64(text: string): Uint8Array {
  const raw = atob(text);
  const bytes = new Uint8Array(raw.length);
  for (let at = 0; at < raw.length; at += 1) bytes[at] = raw.charCodeAt(at);
  return bytes;
}

async function turn<T>(work: () => Promise<T>): Promise<T> {
  if (running >= MOST_AT_ONCE) await new Promise<void>((go) => waiting.push(go));
  running += 1;
  try {
    return await work();
  } finally {
    running -= 1;
    waiting.shift()?.();
  }
}

const indexState = (state: Uint8Array): Promise<CanvasIndexEntry> => {
  const nativeIndexer = canvasLinksIndexerPort.maybe();
  if (nativeIndexer) return nativeIndexer(state);
  return Promise.resolve(indexCanvasStateJs(state));
};

function forget(spaceId: string, id: string) {
  const prefix = `${spaceId}:${id}:`;
  for (const key of [...entries.keys()]) if (key.startsWith(prefix)) entries.delete(key);
}

function listen() {
  if (listening) return;
  listening = true;
  onArtifactChange((change) => {
    const list = lists.get(change.spaceId);
    if (change.kind === "deleted") {
      forget(change.spaceId, change.id);
      if (list)
        lists.set(
          change.spaceId,
          list.then((items) => items.filter((item) => item.id !== change.id)),
        );
      return;
    }
    const artifact = change.artifact;
    if (!isCanvasArtifact(artifact)) return;
    forget(change.spaceId, artifact.id);
    if (!list) return;
    lists.set(
      change.spaceId,
      list.then((items) => [artifact, ...items.filter((item) => item.id !== artifact.id)]),
    );
    void canvasEntry(artifact);
  });
}

export function spaceCanvases(spaceId: string): Promise<Artifact[]> {
  listen();
  let list = lists.get(spaceId);
  if (!list) {
    list = artifactsAPI.list(spaceId).then((items) => items.filter(isCanvasArtifact));
    list.catch(() => lists.delete(spaceId));
    lists.set(spaceId, list);
  }
  return list;
}

export function canvasEntry(artifact: Artifact): Promise<CanvasIndexEntry | null> {
  listen();
  const key = entryKey(artifact);
  let entry = entries.get(key);
  if (!entry) {
    entry = turn(async () => {
      const blob = await artifactsAPI.content(
        artifact.space_id,
        artifact.id,
        artifact.current_version,
      );
      const file = readCanvasFile(await blob.text());
      return indexState(file?.state ? fromBase64(file.state) : new Uint8Array());
    }).catch(() => {
      entries.delete(key);
      return null;
    });
    entries.set(key, entry);
  }
  return entry;
}

export function liveEntry(doc: Y.Doc): Promise<CanvasIndexEntry | null> {
  let state = live.get(doc);
  if (!state) {
    const made = { dirty: true, entry: null as Promise<CanvasIndexEntry | null> | null };
    doc.on("update", () => {
      made.dirty = true;
    });
    live.set(doc, made);
    state = made;
  }
  if (state.dirty || !state.entry) {
    state.dirty = false;
    state.entry = indexState(Y.encodeStateAsUpdate(doc)).catch(() => null);
  }
  return state.entry;
}

export async function spaceIndex(
  spaceId: string,
  current?: { id: string; doc: Y.Doc },
): Promise<{ canvases: IndexedCanvas[]; partial: boolean }> {
  const artifacts = await spaceCanvases(spaceId);
  const canvases = await Promise.all(
    artifacts.map(async (artifact) => ({
      artifact,
      entry:
        current && artifact.id === current.id
          ? await liveEntry(current.doc)
          : await canvasEntry(artifact),
    })),
  );
  return { canvases, partial: canvases.some((canvas) => !canvas.entry) };
}
