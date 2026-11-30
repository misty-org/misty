import { useState, type ReactNode } from "react";
import {
  TagDots,
  type CollectionColumn,
  type CollectionItem,
  type ColumnBrowserRow,
} from "@misty/ui";
import {
  FileNameIcon,
  frameUrl,
  previewKind,
  sourceThumbnailUrl,
  thumbnailUrl,
} from "@/features/files";
import { formatBytes, formatDate, isPictured, kindOf } from "./format";
import { isMac } from "./key_labels";
import { itemShape, type FileItem } from "./model";

const THUMBNAIL_PX = 256;

export const fileColumns: CollectionColumn[] = [
  {
    key: "modified",
    label: "Modified",
    render: (item) => item.updated,
    sortValue: (item) => item.sortValues?.modified,
  },
  {
    key: "size",
    label: "Size",
    render: (item) => String(item.metadata?.Size ?? "—"),
    sortValue: (item) => item.sortValues?.size,
  },
  {
    key: "kind",
    label: "Kind",
    render: (item) => item.category,
    sortValue: (item) => item.category,
  },
];

export const itemIcon = (item: FileItem) => (
  <FileNameIcon name={item.name} kind={itemShape(item)} />
);

const tagMarks = (item: FileItem) => (item.tags.length ? <TagDots tags={item.tags} /> : undefined);

export function thumbnailFor(item: FileItem): string | undefined {
  if (item.folder || !isPictured(item.name)) return undefined;
  const from = item.source;
  if (from.kind === "disk") return thumbnailUrl(from.entry.path, item.modifiedMs, THUMBNAIL_PX);
  if (from.kind === "source")
    return sourceThumbnailUrl(
      from.source,
      from.stat.path,
      from.stat.etag ?? String(from.stat.modified),
      THUMBNAIL_PX,
    );
  return undefined;
}

function Thumbnail({ url, fallback }: { url: string; fallback: ReactNode }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (failed === url) return fallback;
  return <img alt="" src={url} loading="lazy" decoding="async" onError={() => setFailed(url)} />;
}

function preview(item: FileItem): ReactNode {
  const url = thumbnailFor(item);
  return url ? <Thumbnail url={url} fallback={itemIcon(item)} /> : undefined;
}

const sizeText = (item: FileItem) => (itemShape(item) === "folder" ? "—" : formatBytes(item.size));

export function collectionItem(
  item: FileItem,
  options: {
    onOpen(item: FileItem): void;
    menu: () => ReactNode;
    onMenuOpen(): void;
    dropTarget: boolean;
  },
): CollectionItem {
  return {
    id: item.id,
    title: item.name,
    icon: itemIcon(item),
    preview: preview(item),
    category: kindOf(item),
    updated: formatDate(item.modifiedMs),
    metadata: { Size: sizeText(item) },
    sortValues: {
      modified: item.modifiedMs,
      size: itemShape(item) === "folder" ? undefined : item.size,
    },
    marks: tagMarks(item),
    snippet: item.found?.snippet || undefined,
    frames: framesFor(item),
    snippetAt: item.found?.atMs !== undefined ? momentOf(item.found.atMs) : undefined,
    dropTarget: options.dropTarget,
    menu: options.menu,
    menuLabel: `Actions for ${item.name}`,
    onMenuOpen: options.onMenuOpen,
    onOpen: () => options.onOpen(item),
    selectable: true,
  };
}

const FRAME_COUNT = 10;

function framesFor(item: FileItem): string[] | undefined {
  if (item.folder || item.source.kind !== "disk" || !isMac) return undefined;
  if (previewKind(item.name, "") !== "video") return undefined;
  const path = item.source.entry.path;
  return Array.from({ length: FRAME_COUNT }, (_, index) =>
    frameUrl(path, index, item.modifiedMs, THUMBNAIL_PX),
  );
}

function momentOf(ms: number) {
  const seconds = Math.floor(ms / 1000);
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = String(seconds % 60).padStart(2, "0");
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

export function columnRow(item: FileItem, cut: boolean): ColumnBrowserRow {
  return {
    id: item.id,
    label: item.name,
    icon: itemIcon(item),
    folder: item.folder,
    dim: item.hidden || cut,
    marks: tagMarks(item),
  };
}
