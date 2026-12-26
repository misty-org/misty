import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import { registerPendingArtifact } from "@/features/spaces/artifacts/artifact_handoff";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomKinds, type RoomKind } from "@/features/spaces/rooms/room_kinds";
import { getBlankDocxBytes, getBlankPptxBytes, getBlankXlsxBytes } from "./library_warmup";

/** What the New menus make. */
export type NewKind = "notebook" | RoomKind;

export const newKinds: readonly [RoomKind, string][] = [
  ["page", "Page"],
  ["docs", "Doc"],
  ["sheets", "Sheet"],
  ["slides", "Slides"],
  ["whiteboard", "Whiteboard"],
];

export const untitled: Record<NewKind, string> = {
  notebook: "Untitled notebook",
  page: "Untitled page",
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

async function starter(kind: RoomKind): Promise<Blob> {
  const info = roomKinds[kind];
  const blank = blankOffice[kind];
  if (!blank) return new Blob([info.starter], { type: info.mime });
  const raw = await blank();
  const copy = new Uint8Array(raw.byteLength);
  copy.set(raw);
  return new Blob([copy], { type: info.mime });
}

export interface NewPlace {
  /** The notebook it is made in. It follows who can see the notebook. */
  notebookId?: string;
  /** Loose, it is private unless made among what is shared. */
  shared?: boolean;
}

const placed = ({ notebookId, shared }: NewPlace) =>
  notebookId ? { notebook_id: notebookId } : { shared: shared === true };

export const extensionFor = (kind: NewKind) =>
  kind === "notebook" ? "notebook" : roomKinds[kind].extension;

/** Makes it on the server. Nothing shows it until it is announced. */
export async function makeLibraryItem(spaceId: string, kind: NewKind, place: NewPlace = {}) {
  const room = kind === "notebook" ? "page" : kind;
  return artifactsAPI.create(
    spaceId,
    `${untitled[kind]}.${extensionFor(kind)}`,
    await starter(room),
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
  const placeholder: Artifact = {
    id,
    space_id: spaceId,
    name: `${untitled[kind]}.${extensionFor(kind)}`,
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
