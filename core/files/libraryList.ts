import { extensionOf, fileKind, fileKindNames, fileTitle } from "./fileKinds";

/** What a Library's list needs to know about a file. */
interface LibraryListed {
  name: string;
  mime: string;
  size: number;
  updated_at: string;
}

export type ArtifactKind =
  | "image"
  | "video"
  | "audio"
  | "pdf"
  | "text"
  | "data"
  | "sheet"
  | "archive"
  | "other";

const byExtension: Record<string, ArtifactKind> = {
  html: "text",
  htm: "text",
  md: "text",
  txt: "text",
  markdown: "text",
  json: "data",
  yaml: "data",
  yml: "data",
  xml: "data",
  csv: "sheet",
  tsv: "sheet",
  xlsx: "sheet",
  zip: "archive",
  gz: "archive",
  tar: "archive",
};

export function artifactKind(artifact: Pick<LibraryListed, "mime" | "name">): ArtifactKind {
  const mime = artifact.mime.toLowerCase();
  if (mime.startsWith("image/")) return "image";
  if (mime.startsWith("video/")) return "video";
  if (mime.startsWith("audio/")) return "audio";
  if (mime === "application/pdf") return "pdf";
  const known = byExtension[extensionOf(artifact.name)];
  if (known) return known;
  if (mime === "application/json") return "data";
  if (mime === "text/csv") return "sheet";
  if (mime.startsWith("text/")) return "text";
  return "other";
}

export const artifactKindNames: Record<ArtifactKind, string> = {
  image: "Image",
  video: "Video",
  audio: "Audio",
  pdf: "PDF document",
  text: "Text",
  data: "Data",
  sheet: "Spreadsheet",
  archive: "Archive",
  other: "File",
};

/** What a file is, in the words its details and the search use. */
export function artifactTypeLabel(artifact: Pick<LibraryListed, "mime" | "name">): string {
  const visual = fileKind(artifact.name, artifact.mime);
  if (visual !== "file") return fileKindNames[visual];
  return artifactKindNames[artifactKind(artifact)];
}

export type ArtifactSortOrder = "updated" | "name" | "type" | "size";
type ArtifactSortDirection = "asc" | "desc";

export function sortArtifacts<Item extends LibraryListed>(
  artifacts: readonly Item[],
  order: ArtifactSortOrder,
  direction: ArtifactSortDirection,
): Item[] {
  const list = [...artifacts];
  if (order === "name")
    list.sort((a, b) =>
      fileTitle(a.name).localeCompare(fileTitle(b.name), undefined, {
        numeric: true,
        sensitivity: "base",
      }),
    );
  else if (order === "type")
    list.sort((a, b) =>
      artifactTypeLabel(a).localeCompare(artifactTypeLabel(b), undefined, { sensitivity: "base" }),
    );
  else if (order === "size") list.sort((a, b) => b.size - a.size);
  else list.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  return direction === "desc" ? list.reverse() : list;
}

const day = 86_400_000;
export function updatedSince(filter: string, now: number): number | null {
  switch (filter) {
    case "today": {
      const start = new Date(now);
      start.setHours(0, 0, 0, 0);
      return start.getTime();
    }
    case "week":
      return now - 7 * day;
    case "month":
      return now - 30 * day;
    default:
      return null;
  }
}

/** Whether what was typed is in a file's name or in what it is called. */
export const libraryMatches = (file: Pick<LibraryListed, "mime" | "name">, needle: string) =>
  !needle ||
  file.name.toLocaleLowerCase().includes(needle) ||
  artifactTypeLabel(file).toLocaleLowerCase().includes(needle);

const dateFormat = new Intl.DateTimeFormat([], {
  month: "short",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function formatArtifactDate(at: string): string {
  const ms = Date.parse(at);
  return Number.isFinite(ms) ? dateFormat.format(ms) : "";
}

/** The server names these only by a code. */
export const libraryFailures: Record<string, string> = {
  storage_limit: "This Space is out of storage. Delete some artifacts or versions to make room.",
  current_version: "The current version can't be deleted. Restore another version first.",
};
