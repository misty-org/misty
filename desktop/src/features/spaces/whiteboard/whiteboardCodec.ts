import type * as Y from "yjs";
import { whiteboardText } from "@misty/core/files/whiteboardFile";
import type { RoomCodec } from "@features/spaces/rooms/useJsonRoom";

export const ELEMENTS_MAP = "elements";
export const FILES_MAP = "files";
export const FLOWS_MAP = "flows";
const EXCALIDRAW_MIME = "application/vnd.excalidraw+json";

export interface StoredElement {
  id: string;
  isDeleted?: boolean;
  index?: string | null;
  [key: string]: unknown;
}

export interface StoredFile {
  id: string;
  [key: string]: unknown;
}

export interface CanvasFlowStep {
  id: string;
  elementId: string;
  label: string;
  note?: string;
}

export interface CanvasFlow {
  id: string;
  name: string;
  steps: CanvasFlowStep[];
}

export function loadWhiteboard(doc: Y.Doc, text: string): void {
  let parsed: { elements?: unknown; files?: unknown; flows?: unknown } | null = null;
  try {
    parsed = JSON.parse(text) as { elements?: unknown; files?: unknown; flows?: unknown };
  } catch {
    parsed = null;
  }
  const elements = doc.getMap<StoredElement>(ELEMENTS_MAP);
  const files = doc.getMap<StoredFile>(FILES_MAP);
  const flows = doc.getMap<CanvasFlow>(FLOWS_MAP);
  doc.transact(() => {
    elements.clear();
    files.clear();
    flows.clear();
    if (Array.isArray(parsed?.elements)) {
      for (const raw of parsed.elements) {
        if (raw && typeof raw === "object" && typeof (raw as { id?: unknown }).id === "string") {
          const el = raw as StoredElement;
          elements.set(el.id, el);
        }
      }
    }
    if (parsed?.files && typeof parsed.files === "object" && !Array.isArray(parsed.files)) {
      for (const file of Object.values(parsed.files as Record<string, StoredFile>)) {
        if (file && typeof file.id === "string") files.set(file.id, file);
      }
    }
    if (Array.isArray(parsed?.flows)) {
      for (const raw of parsed.flows) {
        if (
          raw &&
          typeof raw === "object" &&
          typeof (raw as { id?: unknown }).id === "string" &&
          typeof (raw as { name?: unknown }).name === "string" &&
          Array.isArray((raw as { steps?: unknown }).steps)
        ) {
          const flow = raw as CanvasFlow;
          flows.set(flow.id, flow);
        }
      }
    }
  }, "load");
}

export function saveWhiteboard(doc: Y.Doc): string {
  const elements = [...doc.getMap<StoredElement>(ELEMENTS_MAP).values()]
    .filter((element) => !element.isDeleted)
    .sort((left, right) => ((left.index ?? "") < (right.index ?? "") ? -1 : 1));
  const files: Record<string, StoredFile> = {};
  for (const [id, file] of doc.getMap<StoredFile>(FILES_MAP)) {
    files[id] = file;
  }
  const flows = [...doc.getMap<CanvasFlow>(FLOWS_MAP).values()];
  return whiteboardText(elements, files, flows);
}

function partsOf(text: string) {
  const file = JSON.parse(text) as {
    elements?: StoredElement[];
    files?: Record<string, StoredFile>;
    flows?: CanvasFlow[];
  };
  return {
    [ELEMENTS_MAP]: file.elements ?? [],
    [FILES_MAP]: Object.values(file.files ?? {}),
    [FLOWS_MAP]: file.flows ?? [],
  };
}

/** Puts what an agent added, changed or took away on the open board. What it left alone stays as people have it now. */
export function mergeWhiteboard(doc: Y.Doc, before: string, after: string): void {
  const [old, now] = [partsOf(before), partsOf(after)];
  for (const name of [ELEMENTS_MAP, FILES_MAP, FLOWS_MAP] as const) {
    const open = doc.getMap<{ id: string }>(name);
    const was = new Map(old[name].map((one) => [one.id, JSON.stringify(one)]));
    for (const one of now[name]) {
      if (was.get(one.id) !== JSON.stringify(one)) open.set(one.id, one);
      was.delete(one.id);
    }
    for (const gone of was.keys()) open.delete(gone);
  }
}

export const whiteboardCodec: RoomCodec = {
  merge: mergeWhiteboard,
  load: loadWhiteboard,
  save: saveWhiteboard,
  mime: EXCALIDRAW_MIME,
};
