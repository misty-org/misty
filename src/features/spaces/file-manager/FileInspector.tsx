// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { FileSearch } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  CopyButton,
  EmptyState,
  ErrorState,
  ListRowSkeleton,
  notify,
  PaneLoading,
  PropertyList,
  Separator,
  Surface,
  TagDots,
  Text,
  TreeRow,
  type PropertyListItem,
} from "@misty/ui";
import { FileVersions } from "./FileVersions";
import { usePersonalAgentsStore } from "@/features/agents";
import { disk, type AgentChange, type FileInfo, type FolderSize } from "@/features/files";
import { FilePreview } from "./FilePreview";
import { FootageSection, isFootage } from "./FootageSection";
import {
  captionRows,
  copyRows,
  labelRows,
  mediaRows,
  useCaption,
  useCopies,
  useLabels,
  useMedia,
} from "./InspectorFacts";
import { countText, formatBytes, formatDate, kindOf, messageOf } from "./format";
import { itemIcon } from "./FileItems";
import { localPath, parentOf, placeInside, type FileItem, type FilesPlace } from "./model";
import { sourceOf } from "./sources";
import { useListing } from "./store/listing_cache";
import { newOpId } from "./use_operations";

const SETTLE_MS = 150;

function useSettled() {
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(true), SETTLE_MS);
    return () => clearTimeout(timer);
  }, []);
  return settled;
}

type Loaded =
  | { status: "loading" }
  | { status: "failed"; message: string }
  | { status: "ready"; info: FileInfo };

function useInfo(path: string | undefined, folder: boolean, settled: boolean) {
  const [state, setState] = useState<Loaded>({ status: "loading" });
  const [size, setSize] = useState<FolderSize | null>(null);
  useEffect(() => {
    if (!path || !settled) return;
    let live = true;
    let sizing = false;
    const opId = newOpId();
    setState({ status: "loading" });
    setSize(null);
    void disk.info(path).then(
      (info) => live && setState({ status: "ready", info }),
      (cause) =>
        live &&
        setState({ status: "failed", message: messageOf(cause, "Its details couldn't be read.") }),
    );
    if (folder) {
      sizing = true;
      void disk
        .folderSize(path, opId)
        .then(
          (next) => live && setSize(next),
          () => undefined,
        )
        .finally(() => {
          sizing = false;
        });
    }
    return () => {
      live = false;
      if (sizing) void disk.cancel(opId).catch(() => undefined);
    };
  }, [path, folder, settled]);
  return { state, size };
}

function Checksum({ path }: { path: string }) {
  const [sum, setSum] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setSum(null), [path]);
  if (sum)
    return (
      <span className="flex min-w-0 items-center gap-1">
        <Text size="meta" full>
          {sum}
        </Text>
        <CopyButton value={sum} label="Copy checksum" />
      </span>
    );
  return (
    <Button
      variant="quiet"
      size="sm"
      disabled={busy}
      onClick={() => {
        setBusy(true);
        void disk
          .checksum(path)
          .then(setSum, () => undefined)
          .finally(() => setBusy(false));
      }}
    >
      Calculate
    </Button>
  );
}

function ChangedBy({ path, change }: { path: string; change: AgentChange }) {
  const name = usePersonalAgentsStore(
    (state) => state.agents.find((agent) => agent.id === change.agentId)?.name ?? "An agent",
  );
  const [busy, setBusy] = useState(false);
  const replaced = change.replaced;
  return (
    <span className="flex min-w-0 items-center gap-2">
      <Text size="meta">{`${name}, ${formatDate(change.at)}`}</Text>
      {replaced ? (
        <Button
          size="sm"
          variant="quiet"
          disabled={busy}
          onClick={() => {
            setBusy(true);
            void disk
              .undoAgentChange(path, replaced)
              .then(
                () => notify({ message: "The earlier version is back." }),
                (cause) =>
                  notify({ message: messageOf(cause, "It couldn't be undone."), tone: "error" }),
              )
              .finally(() => setBusy(false));
          }}
        >
          Undo
        </Button>
      ) : null}
    </span>
  );
}

function useAgentChange(path: string | undefined, settled: boolean) {
  const [change, setChange] = useState<AgentChange | null>(null);
  useEffect(() => {
    setChange(null);
    if (!path || !settled) return;
    let live = true;
    void disk.agentChanges(path).then(
      (rows) => live && setChange(rows[0] ?? null),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [path, settled]);
  return change;
}

function diskRows(
  item: FileItem,
  info: FileInfo,
  size: FolderSize | null,
  change: AgentChange | null,
): PropertyListItem[] {
  const rows: PropertyListItem[] = [
    { label: "Name", value: item.name },
    { label: "Kind", value: info.kindLabel || kindOf(item) },
    {
      label: "Size",
      value: item.folder
        ? size
          ? `${formatBytes(size.bytes)}, ${countText(size.items)}`
          : "—"
        : formatBytes(info.entry.size),
    },
    { label: "Path", value: info.entry.path },
    ...(item.folder && size ? [{ label: "Items", value: countText(size.items) }] : []),
    { label: "Modified", value: formatDate(info.entry.modifiedMs) },
    { label: "Created", value: formatDate(info.entry.createdMs) },
  ];
  if (info.dimensions)
    rows.push({
      label: "Dimensions",
      value: `${info.dimensions.width} × ${info.dimensions.height}`,
    });
  if (info.defaultApp) rows.push({ label: "Opens with", value: info.defaultApp });
  if (info.entry.linkTarget) rows.push({ label: "Original", value: info.entry.linkTarget });
  if (info.entry.tags?.length)
    rows.push({ label: "Tags", value: <TagDots tags={info.entry.tags} /> });
  rows.push({ label: "Permissions", value: info.permissions });
  if (info.owner) rows.push({ label: "Owner", value: info.owner });
  if (!item.folder) rows.push({ label: "Checksum", value: <Checksum path={info.entry.path} /> });
  if (change)
    rows.push({
      label: "Changed by",
      value: <ChangedBy path={info.entry.path} change={change} />,
    });
  return rows;
}

function otherRows(item: FileItem): PropertyListItem[] {
  const source = item.source;
  const rows: PropertyListItem[] = [
    { label: "Name", value: item.name },
    { label: "Kind", value: kindOf(item) },
    { label: "Size", value: item.folder ? "—" : formatBytes(item.size) },
  ];
  if (source.kind === "project") {
    rows.push(
      { label: "Where", value: parentOf(source.path) },
      { label: "Modified", value: formatDate(item.modifiedMs) },
    );
  } else if (source.kind === "trash") {
    rows.push(
      { label: "From", value: parentOf(source.item.originalPath) },
      { label: "Moved", value: formatDate(item.modifiedMs) },
    );
  }
  return rows;
}

function FolderPreview({
  item,
  from,
  hidden,
  onOpen,
}: {
  item: FileItem;
  from: FilesPlace;
  hidden: boolean;
  onOpen(item: FileItem): void;
}) {
  const [place] = useState(() => placeInside(item, from));
  const listing = useListing(place, hidden);
  const items = listing.items;
  if (listing.status === "failed")
    return (
      <ErrorState
        inline
        title="This folder couldn't be read"
        line={listing.error ?? "This folder couldn't be read."}
      />
    );
  if (items === null) return <ListRowSkeleton label="What the folder holds" rows={5} />;
  if (!items.length) return <EmptyState inline line="This folder is empty." />;
  return (
    <div role="list" aria-label={`In ${item.name}`} className="grid content-start p-1">
      {items.slice(0, 60).map((inside) => (
        <TreeRow
          key={inside.id}
          label={inside.name}
          icon={itemIcon(inside)}
          end={
            inside.folder ? undefined : (
              <Text size="meta" tone="muted">
                {formatBytes(inside.size)}
              </Text>
            )
          }
          onOpen={() => onOpen(inside)}
        />
      ))}
    </div>
  );
}

function ItemDetails({
  item,
  from,
  hidden,
  selection,
  onOpen,
}: {
  item: FileItem;
  from: FilesPlace;
  hidden: boolean;
  selection?: PropertyListItem;
  onOpen(item: FileItem): void;
}) {
  const settled = useSettled();
  const disked = item.source.kind === "disk" ? localPath(item) : undefined;
  const { state, size } = useInfo(disked, item.folder, settled);
  const change = useAgentChange(disked, settled);
  const media = useMedia(item, settled);
  const copies = useCopies(item, settled);
  const labels = useLabels(item, settled);
  const caption = useCaption(item, settled);
  const source = sourceOf(item);
  const previewed = !item.folder && !source.inTrash;
  const folderPreview = item.folder && placeInside(item, from) !== undefined;
  const withSelection = (rows: PropertyListItem[]) => (selection ? [selection, ...rows] : rows);
  return (
    <div className="flex flex-col">
      {previewed || folderPreview ? (
        <Surface tone="card" radius="lg" className="relative h-52 min-h-0 overflow-y-auto">
          {!settled ? null : previewed ? (
            <FilePreview key={item.id} item={item} compact />
          ) : (
            <FolderPreview item={item} from={from} hidden={hidden} onOpen={onOpen} />
          )}
        </Surface>
      ) : null}
      <Separator className="mt-3" />
      <div className="px-3 pt-3">
        {!disked ? (
          <PropertyList
            layout="info"
            label="Details"
            items={withSelection([
              ...otherRows(item),
              ...mediaRows(media, false),
              ...captionRows(caption),
              ...labelRows(labels),
              ...copyRows(copies),
            ])}
          />
        ) : state.status === "loading" ? (
          <PaneLoading inline label="Reading its details" />
        ) : state.status === "failed" ? (
          <ErrorState inline title="Its details couldn't be read" line={state.message} />
        ) : (
          <PropertyList
            layout="info"
            label="Details"
            items={withSelection([
              ...diskRows(item, state.info, size, change),
              ...mediaRows(media, Boolean(state.info.dimensions)),
              ...captionRows(caption),
              ...labelRows(labels),
              ...copyRows(copies),
            ])}
          />
        )}
        {!item.folder && !source.inTrash && disked ? (
          <div className="pt-3">
            <FileVersions of={{ kind: "disk", path: disked }} settled={settled} />
          </div>
        ) : null}
        {!source.inTrash && disked && isFootage(item.name) ? (
          <div className="pt-3">
            <FootageSection path={disked} settled={settled} />
          </div>
        ) : null}
      </div>
    </div>
  );
}

export function FileInspector({
  items,
  lead,
  from,
  hidden,
  onOpen,
}: {
  items: FileItem[];
  lead?: string;
  from: FilesPlace;
  hidden: boolean;
  onOpen(item: FileItem): void;
}) {
  const shown = items.find((item) => item.id === lead) ?? items[items.length - 1];
  const bytes = items.reduce((sum, item) => sum + (item.folder ? 0 : item.size), 0);
  const body = shown ? (
    <ItemDetails
      key={shown.id}
      item={shown}
      from={from}
      hidden={hidden}
      selection={
        items.length > 1
          ? { label: "Selected", value: `${countText(items.length)}, ${formatBytes(bytes)}` }
          : undefined
      }
      onOpen={onOpen}
    />
  ) : (
    <EmptyState icon={FileSearch} line="Select a file to preview it and view its details." />
  );
  return (
    <aside aria-label="Preview" className="flex size-full min-h-0 flex-col overflow-y-auto p-3">
      {body}
    </aside>
  );
}
