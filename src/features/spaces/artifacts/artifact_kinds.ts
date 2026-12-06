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
import type { Artifact } from "./artifact_types";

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

const extensionOf = (name: string) => {
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? name.slice(dot + 1).toLowerCase() : "";
};

const byExtension: Record<string, ArtifactKind> = {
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

export function formatArtifactBytes(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0 B";
  if (value >= 1_000_000_000)
    return `${(value / 1_000_000_000).toFixed(value >= 10_000_000_000 ? 0 : 1)} GB`;
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)} MB`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)} KB`;
  return `${value} B`;
}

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
