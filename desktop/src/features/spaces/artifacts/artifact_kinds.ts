import {
  File,
  FileArchive,
  FileAudio,
  FileCode,
  FileImage,
  FileSpreadsheet,
  FileText,
  FileVideo,
  type LucideIcon,
} from "lucide-react";
import {
  agoText,
  extensionOf,
  fileKind,
  fileKindNames,
  fileTitle,
  formatBytes,
  type FileKind,
} from "@misty/work/files/file_kinds";
import type { Artifact } from "./artifact_types";

export type ArtifactKind =
  "image" | "video" | "audio" | "pdf" | "text" | "data" | "sheet" | "archive" | "other";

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

export function artifactKind(artifact: Pick<Artifact, "mime" | "name">): ArtifactKind {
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

export function htmlArtifact(item: Pick<Artifact, "mime" | "name">) {
  return (
    artifactKind(item) === "text" &&
    (/^text\/html(?:;|$)/i.test(item.mime) || /\.html?$/i.test(item.name))
  );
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

export const artifactKindIcons: Record<ArtifactKind, LucideIcon> = {
  image: FileImage,
  video: FileVideo,
  audio: FileAudio,
  pdf: FileText,
  text: FileText,
  data: FileCode,
  sheet: FileSpreadsheet,
  archive: FileArchive,
  other: File,
};

export const formatArtifactBytes = formatBytes;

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

export const artifactVersionsText = (count: number) =>
  count === 1 ? "1 version" : `${count} versions`;

export type ArtifactVisualKind = FileKind;

export const artifactDisplayTitle = fileTitle;

export const artifactVisualKind = (artifact: Pick<Artifact, "mime" | "name">): FileKind =>
  fileKind(artifact.name, artifact.mime);

export const ARTIFACT_VISUAL_LABELS = fileKindNames;

export function artifactTypeLabel(artifact: Pick<Artifact, "mime" | "name">): string {
  const visual = artifactVisualKind(artifact);
  if (visual !== "file") return ARTIFACT_VISUAL_LABELS[visual];
  return artifactKindNames[artifactKind(artifact)];
}

export const formatArtifactRelativeDate = (at: string): string => agoText(Date.parse(at));

export type ArtifactSortOrder = "updated" | "name" | "type" | "size";

export function sortArtifacts(
  artifacts: Artifact[],
  order: ArtifactSortOrder,
  direction: "asc" | "desc",
): Artifact[] {
  const list = [...artifacts];
  if (order === "name")
    list.sort((a, b) =>
      artifactDisplayTitle(a.name).localeCompare(artifactDisplayTitle(b.name), undefined, {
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
