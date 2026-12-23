import { Cloud } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  TagDots,
  Text,
  Tooltip,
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
import { ComputerThumbnail } from "./ComputerThumbnail";
import { addedMsOf, tagsText } from "./date_added";
import { formatBytes, formatDate, isPictured, kindOf } from "./format";
import { isMac } from "./key_labels";
import { isOnlineOnly, itemShape, type FileItem } from "./model";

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
  {
    key: "tags",
    label: "Tags",
    render: (item) => item.metadata?.Tags,
    sortValue: (item) => item.metadata?.Tags,
    hidden: true,
  },
  {
    key: "added",
    label: "Date added",
    render: (item) => item.metadata?.Added,
    sortValue: (item) => item.sortValues?.added,
    hidden: true,
  },
];

export const itemIcon = (item: FileItem) => (
  <FileNameIcon name={item.name} kind={itemShape(item)} />
);

function itemMarks(item: FileItem): ReactNode {
  const online = isOnlineOnly(item);
  if (!online && !item.tags.length) return undefined;
  return (
    <span className="flex items-center gap-1">
      {online ? (
        <Tooltip content="Only online">
          <Text
            bare
            tone="muted"
            role="img"
            aria-label="Only online"
            className="inline-flex text-micro"
          >
            <Cloud aria-hidden="true" />
          </Text>
        </Tooltip>
      ) : null}
      {item.tags.length ? <TagDots tags={item.tags} /> : null}
    </span>
  );
}

export function thumbnailFor(item: FileItem): string | undefined {
  if (item.folder || isOnlineOnly(item) || !isPictured(item.name)) return undefined;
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
  if (item.source.kind === "computer")
    return item.folder || isOnlineOnly(item) || !isPictured(item.name) ? undefined : (
      <ComputerThumbnail item={item} size={THUMBNAIL_PX} fallback={itemIcon(item)} />
    );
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
  const added = addedMsOf(item);
  return {
    id: item.id,
    title: item.name,
    icon: itemIcon(item),
    preview: preview(item),
    category: kindOf(item),
    updated: formatDate(item.modifiedMs),
    metadata: {
      Size: sizeText(item),
      Tags: tagsText(item),
      Added: added && formatDate(added),
    },
    sortValues: {
      modified: item.modifiedMs,
      size: itemShape(item) === "folder" ? undefined : item.size,
      added,
    },
    marks: itemMarks(item),
    snippet: item.found?.snippet || undefined,
    frames: framesFor(item),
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
  if (isOnlineOnly(item)) return undefined;
  if (previewKind(item.name, "") !== "video") return undefined;
  const path = item.source.entry.path;
  return Array.from({ length: FRAME_COUNT }, (_, index) =>
    frameUrl(path, index, item.modifiedMs, THUMBNAIL_PX),
  );
}

export function columnRow(item: FileItem, cut: boolean): ColumnBrowserRow {
  return {
    id: item.id,
    label: item.name,
    icon: itemIcon(item),
    folder: item.folder,
    dim: item.hidden || cut,
    marks: itemMarks(item),
  };
}
