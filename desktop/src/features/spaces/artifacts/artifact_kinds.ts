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
import { formatBytes } from "@/shared/lib/format";
import type { Artifact } from "./artifact_types";

export type ArtifactKind =
  "image" | "video" | "audio" | "pdf" | "text" | "data" | "sheet" | "archive" | "other";

const extensionOf = (name: string) => {
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? name.slice(dot + 1).toLowerCase() : "";
};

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

export type ArtifactVisualKind =
  "docs" | "canvas" | "whiteboard" | "sheets" | "slides" | "video" | "image" | "note" | "file";

const STRIP_EXTENSIONS =
  /\.(docx|doc|odt|rtf|canvas|excalidraw|board|whiteboard|xlsx|xlsm|ods|pptx|ppsx|potx|md|markdown)$/i;

export function artifactDisplayTitle(name: string): string {
  const stripped = name.replace(STRIP_EXTENSIONS, "").trim();
  return stripped || name;
}

export function artifactVisualKind(artifact: Pick<Artifact, "mime" | "name">): ArtifactVisualKind {
  const ext = extensionOf(artifact.name);
  if (ext === "docx" || ext === "doc" || ext === "odt" || ext === "rtf") return "docs";
  if (ext === "canvas") return "canvas";
  if (ext === "excalidraw" || ext === "board" || ext === "whiteboard") return "whiteboard";
  if (ext === "xlsx" || ext === "xlsm" || ext === "ods" || ext === "csv" || ext === "tsv")
    return "sheets";
  if (ext === "pptx" || ext === "ppsx" || ext === "potx") return "slides";
  if (artifact.mime.toLowerCase().startsWith("video/")) return "video";
  if (artifact.mime.toLowerCase().startsWith("image/")) return "image";
  if (ext === "md" || ext === "markdown" || ext === "txt") return "note";
  return "file";
}

export const ARTIFACT_VISUAL_LABELS: Record<ArtifactVisualKind, string> = {
  docs: "Doc",
  canvas: "Canvas",
  whiteboard: "Whiteboard",
  sheets: "Sheet",
  slides: "Slides",
  video: "Video",
  image: "Image",
  note: "Note",
  file: "File",
};

export function artifactTypeLabel(artifact: Pick<Artifact, "mime" | "name">): string {
  const visual = artifactVisualKind(artifact);
  if (visual !== "file") return ARTIFACT_VISUAL_LABELS[visual];
  return artifactKindNames[artifactKind(artifact)];
}

const shortDateFormat = new Intl.DateTimeFormat([], { month: "short", day: "numeric" });

export function formatArtifactRelativeDate(at: string): string {
  const ms = Date.parse(at);
  if (!Number.isFinite(ms)) return "";
  const diffSec = Math.round((Date.now() - ms) / 1000);
  if (diffSec < 60) return "Just now";
  const diffMin = Math.round(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.round(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h ago`;
  const diffDay = Math.round(diffHr / 24);
  if (diffDay === 1) return "Yesterday";
  if (diffDay < 7) return `${diffDay}d ago`;
  return shortDateFormat.format(ms);
}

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
