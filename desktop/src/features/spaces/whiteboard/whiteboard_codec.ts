import type * as Y from "yjs";
import type { RoomCodec } from "@/features/spaces/rooms/use_json_room";

export const ELEMENTS_MAP = "elements";
export const FILES_MAP = "files";
export const EXCALIDRAW_MIME = "application/vnd.excalidraw+json";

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

export function whiteboardScope(doc: Y.Doc): Y.AbstractType<unknown>[] {
  return [
    doc.getMap(ELEMENTS_MAP) as unknown as Y.AbstractType<unknown>,
    doc.getMap(FILES_MAP) as unknown as Y.AbstractType<unknown>,
  ];
}

export function loadWhiteboard(doc: Y.Doc, text: string): void {
  let parsed: { elements?: unknown; files?: unknown } | null = null;
  try {
    parsed = JSON.parse(text) as { elements?: unknown; files?: unknown };
  } catch {
    parsed = null;
  }
  const elements = doc.getMap<StoredElement>(ELEMENTS_MAP);
  const files = doc.getMap<StoredFile>(FILES_MAP);
  doc.transact(() => {
    elements.clear();
    files.clear();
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
  return `${JSON.stringify({ type: "excalidraw", version: 2, source: "misty", elements, appState: {}, files }, null, 2)}\n`;
}

export const whiteboardCodec: RoomCodec = {
  load: loadWhiteboard,
  save: saveWhiteboard,
  mime: EXCALIDRAW_MIME,
};
