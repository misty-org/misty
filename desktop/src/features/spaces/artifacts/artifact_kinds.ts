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
  fileKind,
  fileKindNames,
  fileTitle,
  formatBytes,
  type FileKind,
} from "@misty/work/files/file_kinds";
import { artifactKind, type ArtifactKind } from "@misty/work/files/library_list";
import type { Artifact } from "./artifact_types";

export {
  artifactKind,
  artifactKindNames,
  artifactTypeLabel,
  formatArtifactDate,
  sortArtifacts,
  type ArtifactKind,
  type ArtifactSortOrder,
} from "@misty/work/files/library_list";

export function htmlArtifact(item: Pick<Artifact, "mime" | "name">) {
  return (
    artifactKind(item) === "text" &&
    (/^text\/html(?:;|$)/i.test(item.mime) || /\.html?$/i.test(item.name))
  );
}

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

export const artifactVersionsText = (count: number) =>
  count === 1 ? "1 version" : `${count} versions`;

export type ArtifactVisualKind = FileKind;

export const artifactDisplayTitle = fileTitle;

export const artifactVisualKind = (artifact: Pick<Artifact, "mime" | "name">): FileKind =>
  fileKind(artifact.name, artifact.mime);

export const ARTIFACT_VISUAL_LABELS = fileKindNames;

export const formatArtifactRelativeDate = (at: string): string => agoText(Date.parse(at));
