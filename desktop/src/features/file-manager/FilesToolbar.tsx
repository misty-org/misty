// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import {
  ArrowRightLeft,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ArrowUpDown,
  SquareTerminal,
  ClipboardCopy,
  ClipboardPaste,
  Columns2,
  Columns3,
  Copy,
  Eraser,
  Eye,
  FilePlus,
  Files,
  FolderPlus,
  History,
  LayoutGrid,
  List,
  Minus,
  MoreHorizontal,
  Pencil,
  Plus,
  Redo2,
  RotateCcw,
  RotateCw,
  Scissors,
  SquarePlus,
  Trash2,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import { type ReactNode, type RefObject } from "react";
import { usePlacesStore } from "./use_files_places";
import {
  ActionBar,
  CollectionFilterMenu,
  CollectionViewToggle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FramedBar,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  PathField,
  type ActionBarItem,
  type CollectionZoom,
  type PathFieldSegment,
} from "@misty/ui";
import { ShortcutText } from "@/features/shortcuts";
import { FilesSearch, type SearchSuggest } from "./FilesSearch";
import {
  dateOptions,
  filtering,
  kindOptions,
  noFilters,
  sizeOptions,
  whereOptions,
  type FilesFilters,
} from "./search_filters";
import { keys } from "./key_labels";
import type { FilesSort, FilesView } from "./files_choices";

export type { FilesView } from "./files_choices";

const views: { value: FilesView; label: string; icon: LucideIcon }[] = [
  { value: "grid", label: "Grid view", icon: LayoutGrid },
  { value: "list", label: "List view", icon: List },
  { value: "columns", label: "Column view", icon: Columns3 },
];

type Run = (() => void) | undefined;

export interface FilesNavBarProps {
  back(): void;
  forward(): void;
  canBack: boolean;
  canForward: boolean;
  up?: () => void;
  refresh(): void;
  path: ReadonlyArray<PathFieldSegment>;
  typed: string;
  onPath?: (text: string) => void;
  pathEdit: number;
  query: string;
  onQuery(query: string): void;
  filters: FilesFilters;
  onFilters(filters: FilesFilters): void;
  searchRef: RefObject<HTMLInputElement | null>;
  searchLabel: string;
  suggest?: SearchSuggest;
  onTransfers?: () => void;
  twoPanes: { on: boolean; toggle(): void };
}

export function FilesNavBar(props: FilesNavBarProps) {
  const tagNames = usePlacesStore((store) => store.tags).map((tag) => tag.name);
  return (
    <FramedBar
      size="main"
      start={
        <>
          <div role="toolbar" aria-label="Navigation" className="flex shrink-0 items-center gap-1">
            <IconButton
              label="Back"
              shortcut={keys.back}
              disabled={!props.canBack}
              onClick={props.back}
            >
              <ArrowLeft />
            </IconButton>
            <IconButton
              label="Forward"
              shortcut={keys.forward}
              disabled={!props.canForward}
              onClick={props.forward}
            >
              <ArrowRight />
            </IconButton>
            <IconButton
              label="Enclosing folder"
              shortcut={keys.up}
              disabled={!props.up}
              onClick={props.up}
            >
              <ArrowUp />
            </IconButton>
            <IconButton label="Refresh" onClick={props.refresh}>
              <RotateCw />
            </IconButton>
          </div>
          <PathField
            label="Path"
            framed
            className="min-w-0 flex-1"
            segments={props.path}
            value={props.typed}
            onSubmit={props.onPath}
            editRequest={props.pathEdit}
            placeholder="Type a folder's path"
          />
        </>
      }
    >
      <CollectionFilterMenu
        label="Filter"
        active={filtering(props.filters) || props.filters.where !== "here"}
        onReset={() => props.onFilters(noFilters)}
        groups={[
          {
            label: "Kind",
            value: props.filters.kind,
            options: kindOptions,
            onChange: (kind) =>
              props.onFilters({ ...props.filters, kind: kind as FilesFilters["kind"] }),
          },
          {
            label: "Size",
            value: props.filters.size,
            options: sizeOptions,
            onChange: (size) =>
              props.onFilters({ ...props.filters, size: size as FilesFilters["size"] }),
          },
          {
            label: "Date modified",
            value: props.filters.modified,
            options: dateOptions,
            onChange: (modified) =>
              props.onFilters({ ...props.filters, modified: modified as FilesFilters["modified"] }),
          },
          {
            label: "Search in",
            value: props.filters.where,
            options: whereOptions,
            onChange: (where) =>
              props.onFilters({ ...props.filters, where: where as FilesFilters["where"] }),
          },
          ...(tagNames.length
            ? [
                {
                  label: "Tags",
                  value: "",
                  options: tagNames.map((name) => ({ value: name, label: name })),
                  onChange: () => undefined,
                  picked: props.filters.tags ?? [],
                  onToggle: (name: string, on: boolean) => {
                    const now = props.filters.tags ?? [];
                    props.onFilters({
                      ...props.filters,
                      tags: on ? [...now, name] : now.filter((tag) => tag !== name),
                    });
                  },
                },
              ]
            : []),
        ]}
      />
      <FilesSearch
        query={props.query}
        onQuery={props.onQuery}
        searchRef={props.searchRef}
        label={props.searchLabel}
        suggest={props.suggest}
      />
      <IconButton
        label="Two panes"
        shortcut={keys.twoPanes}
        aria-pressed={props.twoPanes.on}
        onClick={props.twoPanes.toggle}
      >
        <Columns2 />
      </IconButton>
      {props.onTransfers ? (
        <IconButton label="Transfers" onClick={props.onTransfers}>
          <ArrowRightLeft />
        </IconButton>
      ) : null}
    </FramedBar>
  );
}

export interface FilesActionBarProps {
  create?: (kind: "folder" | "file") => void;
  foldersOnly?: boolean;
  undo?: { label?: string; redoLabel?: string; run(): void; redo(): void };
  cut: Run;
  copy: Run;
  paste: Run;
  restore?: { run: Run };
  emptyTrash?: () => void;
  rename: Run;
  /** `label` says what it does to what is picked: only some storage keeps a trash. */
  trash: { label: string; run: Run };
  view: FilesView;
  onView(view: FilesView): void;
  columns: boolean;
  zoom: CollectionZoom;
  onZoom(zoom: CollectionZoom): void;
  more: ReactNode;
  terminal?: () => void;
}

function NewRows({
  create,
  foldersOnly,
}: {
  create(kind: "folder" | "file"): void;
  foldersOnly?: boolean;
}) {
  return (
    <>
      <MenuItem
        icon={FolderPlus}
        label="New folder"
        shortcut={keys.newFolder}
        onSelect={() => create("folder")}
      />
      {foldersOnly ? null : (
        <MenuItem icon={FilePlus} label="New file" onSelect={() => create("file")} />
      )}
    </>
  );
}

export function FilesActionBar(props: FilesActionBarProps) {
  const items: ActionBarItem[] = [];
  if (props.create) {
    const { create, foldersOnly } = props;
    items.push({
      id: "new",
      icon: Plus,
      label: "New",
      priority: 100,
      menu: <NewRows create={create} foldersOnly={foldersOnly} />,
      render: (mode) => (
        <DropdownMenu>
          <MenuTrigger label="New" icon={Plus} iconOnly={mode === "icon"} />
          <DropdownMenuContent align="start" width="sm">
            <NewRows create={create} foldersOnly={foldersOnly} />
          </DropdownMenuContent>
        </DropdownMenu>
      ),
    });
  }
  const tool = (
    id: string,
    icon: LucideIcon,
    label: string,
    shortcut: string | undefined,
    priority: number,
    run: Run,
  ) => {
    const Icon = icon;
    items.push({
      id,
      icon,
      label,
      shortcut,
      priority,
      disabled: !run,
      onSelect: run,
      render: () => (
        <IconButton label={label} shortcut={shortcut} disabled={!run} onClick={run}>
          <Icon />
        </IconButton>
      ),
    });
  };
  if (props.undo) {
    const { label, redoLabel, run, redo } = props.undo;
    tool("undo", Undo2, label ?? "Undo", keys.undo, 60, label ? run : undefined);
    tool("redo", Redo2, redoLabel ?? "Redo", keys.redo, 59, redoLabel ? redo : undefined);
  }
  tool("cut", Scissors, "Cut", keys.cut, 50, props.cut);
  tool("copy", Copy, "Copy", keys.copy, 51, props.copy);
  tool("paste", ClipboardPaste, "Paste", keys.paste, 52, props.paste);
  if (props.restore) tool("restore", RotateCcw, "Put back", undefined, 45, props.restore.run);
  if (props.emptyTrash) tool("empty-trash", Eraser, "Empty Trash", undefined, 44, props.emptyTrash);
  tool("rename", Pencil, "Rename", keys.rename, 40, props.rename);
  tool("trash", Trash2, props.trash.label, keys.trash, 41, props.trash.run);

  const grid = props.view === "grid";
  return (
    <FramedBar
      size="tools"
      start={
        <ActionBar
          label="File actions"
          items={items}
          className="min-w-0 flex-1"
          end={
            <div className="flex shrink-0 items-center gap-5">
              <CollectionViewToggle
                value={props.view}
                onChange={props.onView}
                views={props.columns ? views : views.slice(0, 2)}
              />
              <div
                role="toolbar"
                aria-label="Item size and more"
                className="flex items-center gap-1"
              >
                <IconButton
                  label="Zoom out"
                  disabled={!grid || props.zoom === 0}
                  onClick={() => props.onZoom((props.zoom - 1) as CollectionZoom)}
                >
                  <Minus />
                </IconButton>
                <IconButton
                  label="Zoom in"
                  disabled={!grid || props.zoom === 2}
                  onClick={() => props.onZoom((props.zoom + 1) as CollectionZoom)}
                >
                  <Plus />
                </IconButton>
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <IconButton label="More file actions">
                      <MoreHorizontal />
                    </IconButton>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">{props.more}</DropdownMenuContent>
                </DropdownMenu>
              </div>
              {props.terminal ? (
                <IconButton label="Open terminal" onClick={props.terminal}>
                  <SquareTerminal />
                </IconButton>
              ) : null}
            </div>
          }
        />
      }
    />
  );
}

export interface FilesMoreMenu {
  sort?: { value: FilesSort | undefined; set(next: FilesSort | undefined): void };
  hidden?: { shown: boolean; toggle(): void };
  newTab(): void;
  reopenTab?: () => void;
  refresh(): void;
  copyFolderPath?: () => void;
  copySelectedPath?: () => void;
  duplicates?: () => void;
}

const sortRows: { key: FilesSort["key"]; label: string }[] = [
  { key: "name", label: "Name" },
  { key: "modified", label: "Modified" },
  { key: "size", label: "Size" },
  { key: "kind", label: "Kind" },
  { key: "tags", label: "Tags" },
  { key: "added", label: "Date added" },
];

export function MoreRows({ menu }: { menu: FilesMoreMenu }) {
  const sort = menu.sort;
  return (
    <>
      <MenuItem
        icon={SquarePlus}
        label="New tab"
        shortcut={<ShortcutText commandId="workspace.new_tab" />}
        onSelect={menu.newTab}
      />
      <MenuItem
        icon={History}
        label="Reopen closed tab"
        shortcut={<ShortcutText commandId="workspace.reopen_tab" />}
        disabled={!menu.reopenTab}
        onSelect={menu.reopenTab}
      />
      <MenuSeparator />
      {sort ? (
        <>
          <MenuSubmenu icon={ArrowUpDown} label="Sort">
            <MenuRadioGroup
              value={sort.value?.key ?? "default"}
              onValueChange={(key) =>
                sort.set(
                  key === "default"
                    ? undefined
                    : { key: key as FilesSort["key"], descending: sort.value?.descending ?? false },
                )
              }
            >
              <MenuRadioItem value="default" label="Folders first" />
              {sortRows.map((row) => (
                <MenuRadioItem key={row.key} value={row.key} label={row.label} />
              ))}
            </MenuRadioGroup>
            {sort.value ? (
              <MenuRadioGroup
                value={sort.value.descending ? "descending" : "ascending"}
                onValueChange={(direction) =>
                  sort.value && sort.set({ ...sort.value, descending: direction === "descending" })
                }
              >
                <MenuSeparator />
                <MenuRadioItem value="ascending" label="Ascending" />
                <MenuRadioItem value="descending" label="Descending" />
              </MenuRadioGroup>
            ) : null}
          </MenuSubmenu>
          <MenuSeparator />
        </>
      ) : null}
      {menu.hidden ? (
        <>
          <MenuCheckItem
            icon={Eye}
            label="Show hidden files"
            checked={menu.hidden.shown}
            onCheckedChange={menu.hidden.toggle}
          />
          <MenuSeparator />
        </>
      ) : null}
      <MenuItem icon={RotateCw} label="Refresh" onSelect={menu.refresh} />
      {menu.copyFolderPath ? (
        <MenuItem icon={ClipboardCopy} label="Copy current path" onSelect={menu.copyFolderPath} />
      ) : null}
      {menu.duplicates ? (
        <MenuItem icon={Files} label="Find duplicates" onSelect={menu.duplicates} />
      ) : null}
      {menu.copySelectedPath ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={ClipboardCopy}
            label="Copy selected path"
            shortcut={keys.copyPath}
            onSelect={menu.copySelectedPath}
          />
        </>
      ) : null}
    </>
  );
}
