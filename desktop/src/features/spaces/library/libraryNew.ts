import { markdownToRows, newNote } from "@features/spaces/note/noteEditor";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { announceArtifact } from "@features/spaces/artifacts/artifactEvents";
import { registerPendingArtifact } from "@features/spaces/artifacts/artifactHandoff";
import type { Artifact, ArtifactDocType } from "@features/spaces/artifacts/artifactTypes";
import { docTypeMeta } from "@features/spaces/artifacts/docTypes";
import { saveNote } from "@features/spaces/note/noteCodec";
import { roomKinds, type RoomKind } from "@features/spaces/rooms/roomKinds";
import { getBlankDocxBytes, getBlankPptxBytes, getBlankXlsxBytes } from "./libraryWarmup";

/** What the New menus make. */
export type NewKind = "notebook" | RoomKind;

export const newKinds: readonly [RoomKind, string][] = [
  ["page", "Note"],
  ["docs", "Doc"],
  ["sheets", "Sheet"],
  ["slides", "Slides"],
  ["whiteboard", "Whiteboard"],
];

export const untitled: Record<NewKind, string> = {
  notebook: "Untitled notebook",
  page: "Untitled note",
  docs: "Untitled doc",
  sheets: "Untitled sheet",
  slides: "Untitled slides",
  whiteboard: "Untitled whiteboard",
};

const blankOffice: Partial<Record<RoomKind, () => Promise<Uint8Array>>> = {
  docs: getBlankDocxBytes,
  sheets: getBlankXlsxBytes,
  slides: getBlankPptxBytes,
};

async function starter(kind: RoomKind, title?: string, starterMarkdown?: string): Promise<Blob> {
  const info = roomKinds[kind];
  const blank = blankOffice[kind];
  if (!blank) {
    if (kind === "page" && starterMarkdown) {
      const doc = newNote(title ?? "", await markdownToRows(starterMarkdown));
      try {
        return new Blob([saveNote(doc)], { type: info.mime });
      } finally {
        doc.destroy();
      }
    }
    return new Blob([info.starter], { type: info.mime });
  }
  const raw = await blank();
  const copy = new Uint8Array(raw.byteLength);
  copy.set(raw);
  return new Blob([copy], { type: info.mime });
}

export interface NewPlace {
  /** The notebook it is made in. It follows who can see the notebook. */
  notebookId?: string;
  /** Another document it is nested inside (multi-level nesting). */
  parentArtifactId?: string;
  /** Typed planning/review document kind. */
  docType?: ArtifactDocType;
  /** Linked Space task ID. */
  taskId?: string;
  /** Linked Build/workspace thread ID. */
  threadId?: string;
  /** Optional explicit initial title (without extension). */
  title?: string;
  /** Loose, it is private unless made among what is shared. */
  shared?: boolean;
}

const placed = ({ notebookId, parentArtifactId, docType, taskId, threadId, shared }: NewPlace) => ({
  ...(parentArtifactId
    ? { parent_artifact_id: parentArtifactId }
    : notebookId
      ? { notebook_id: notebookId }
      : { shared: shared === true }),
  ...(docType ? { doc_type: docType } : {}),
  ...(taskId ? { task_id: taskId } : {}),
  ...(threadId ? { thread_id: threadId } : {}),
});

export const extensionFor = (kind: NewKind) =>
  kind === "notebook" ? "notebook" : roomKinds[kind].extension;

function resolvedTitle(kind: NewKind, place: NewPlace): string {
  const explicit = place.title?.trim();
  if (explicit) return explicit.replace(/[\\/]/g, " ").slice(0, 180);
  if (place.docType) {
    return docTypeMeta(place.docType)?.defaultTitle ?? untitled[kind];
  }
  return untitled[kind];
}

/** Makes it on the server. Nothing shows it until it is announced. */
export async function makeLibraryItem(spaceId: string, kind: NewKind, place: NewPlace = {}) {
  const room = kind === "notebook" ? "page" : kind;
  const title = resolvedTitle(kind, place);
  const meta = place.docType ? docTypeMeta(place.docType) : null;
  return artifactsAPI.create(
    spaceId,
    `${title}.${extensionFor(kind)}`,
    await starter(room, title, meta?.starterMarkdown),
    {
      mime: roomKinds[room].mime,
      place: { ...placed(place), ...(kind === "notebook" ? { notebook: true } : {}) },
    },
  );
}

/** Makes something new and says at once where it opens, while the server is still making it. */
export function startLibraryItem(spaceId: string, kind: NewKind, place: NewPlace = {}) {
  const room = kind === "notebook" ? "page" : kind;
  const id = `pending_${crypto.randomUUID()}`;
  const now = new Date().toISOString();
  const title = resolvedTitle(kind, place);
  const placeholder: Artifact = {
    id,
    space_id: spaceId,
    name: `${title}.${extensionFor(kind)}`,
    mime: roomKinds[room].mime,
    size: 0,
    current_version: 1,
    version_count: 1,
    path: "",
    created_by: "",
    updated_by: "",
    created_at: now,
    updated_at: now,
    ...placed(place),
    ...(kind === "notebook" ? { notebook: true } : {}),
  };
  const making = makeLibraryItem(spaceId, kind, place).then((made) => {
    announceArtifact(made);
    return made;
  });
  registerPendingArtifact(
    id,
    placeholder,
    making,
    blankOffice[room] ? new Uint8Array(0) : undefined,
  );
  return { placeholder, making };
}
