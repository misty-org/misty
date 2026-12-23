// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { memo, useMemo } from "react";
import { notify, Portal } from "@misty/ui";
import { disk } from "@/features/files";
import { enclosing, pathSegments, searchLocations, typedPath } from "./browser_parts";
import { canCreateIn, canPasteIn, createsFiles, fail } from "./file_actions";
import { canDropIn, dragAcross, draggedItems } from "./file_drag";
import { FileInspector } from "./FileInspector";
import { FilesListFooter } from "./FilesBottomBar";
import { useFilesChoices } from "./files_choices";
import type { SearchSuggest } from "./FilesSearch";
import { FilesSidebar } from "./FilesSidebar";
import { FilesActionBar, FilesNavBar, MoreRows, type FilesMoreMenu } from "./FilesToolbar";
import { messageOf } from "./format";
import { isMac } from "./key_labels";
import { browsable, parentOf, placeFolder, spotOf, type FileItem } from "./model";
import { wantsNewTab } from "./new_tab_press";
import { usePane } from "./pane_context";
import { pinFolders, pinnable } from "./pins";
import { QuickLook } from "./QuickLook";
import { pathThere, sourceOf } from "./sources";
import { useBrowser } from "./store/browser_store";
import { useTabs, useTabsStore } from "./store/tabs_store";
import { listingKey, refreshListing } from "./store/listing_cache";
import { cancelOperation, useUndo } from "./use_operations";
import { useFreeSpace, usePlacesStore } from "./use_files_places";
import { useTransfers } from "./transfers";
import { useItemTrashWords } from "./trash_words";

function useSelectedItems(shown: Map<string, FileItem>): FileItem[] {
  const selected = useBrowser((state) => state.selected);
  return useMemo(() => [...selected].flatMap((id) => shown.get(id) ?? []), [selected, shown]);
}

export const PaneToolbar = memo(function PaneToolbar({
  shown,
  onTransfers,
  tools,
}: {
  shown: Map<string, FileItem>;
  onTransfers: () => void;
  tools: HTMLElement | null;
}) {
  const { store, actions, changed, searchRef } = usePane();
  const tabs = useTabsStore();
  const two = useTabs((state) => state.sides.length > 1);
  const canReopen = useTabs((state) => state.closed.length > 0);
  const choices = useFilesChoices();
  const place = useBrowser((state) => state.place);
  const canBack = useBrowser((state) => state.at > 0);
  const canForward = useBrowser((state) => state.at < state.history.length - 1);
  const query = useBrowser((state) => state.query);
  const filters = useBrowser((state) => state.filters);
  const pathEdit = useBrowser((state) => state.pathEdit);
  const selectedItems = useSelectedItems(shown);
  const places = usePlacesStore((state) => state.places);
  const undo = useUndo();
  const state = store.getState();

  const go = state.go;
  const segments = pathSegments(place, places, (next, press) =>
    press && wantsNewTab(press) ? tabs.getState().openTab(next) : go(next),
  );
  const title = segments[segments.length - 1]?.label ?? "Files";
  const up = enclosing(place);
  const carried = selectedItems.length > 0 && selectedItems.every(spotOf);
  const one = selectedItems.length === 1 ? selectedItems[0] : undefined;
  const renamable = one !== undefined && sourceOf(one).canRename;
  const trashable =
    selectedItems.length > 0 && selectedItems.every((item) => sourceOf(item).canTrash);
  const inSystemTrash = place.kind === "trash";
  const removal = useItemTrashWords(selectedItems, place);
  const folderPath = typedPath(place);
  const hiddenToggle = browsable(place)
    ? { shown: choices.hidden, toggle: choices.toggleHidden }
    : undefined;
  const duplicates = place.kind === "disk" ? () => actions.duplicates(place.path) : undefined;

  const noFolder = (text: string) =>
    notify({
      message: `There's no folder at “${text}”. Type a whole path, such as ~/Documents.`,
      tone: "error",
    });
  const goPath = (text: string) => {
    if (place.kind === "computer")
      return void pathThere(place.device, text).then(
        (path) => (path ? go({ ...place, path }) : noFolder(text)),
        (cause) => fail(cause, "That folder couldn't open."),
      );
    const home = places?.home;
    const path = home && (text === "~" || text.startsWith("~/")) ? `${home}${text.slice(1)}` : text;
    if (path.startsWith("/") || /^[A-Za-z]:[\\/]/.test(path)) go({ kind: "disk", path });
    else noFolder(text);
  };
  const more: FilesMoreMenu = {
    sort: { value: choices.sort, set: choices.setSort },
    hidden: hiddenToggle,
    newTab: () => tabs.getState().openTab(),
    reopenTab: canReopen ? tabs.getState().reopenTab : undefined,
    refresh: () => {
      refreshListing(listingKey(store.getState().place, choices.hidden));
      changed();
    },
    copyFolderPath: folderPath
      ? () =>
          void navigator.clipboard
            .writeText(folderPath)
            .catch(() => notify({ message: "Couldn't copy the path.", tone: "error" }))
      : undefined,
    copySelectedPath: selectedItems.length ? () => actions.copyPath(selectedItems) : undefined,
    duplicates,
  };
  const terminalAt = place.kind === "disk" ? place.path : undefined;
  const suggest: SearchSuggest = {
    locations: searchLocations(places),
    onPlace: (next) => go(next, { root: true }),
    onEntry: (entry) =>
      entry.kind === "folder"
        ? go({ kind: "disk", path: entry.path })
        : go({ kind: "disk", path: parentOf(entry.path) }, { select: [entry.path] }),
  };
  const columnsShown = choices.view === "columns" && browsable(place);

  return (
    <>
      <FilesNavBar
        back={state.back}
        forward={state.forward}
        canBack={canBack}
        canForward={canForward}
        up={up ? () => go(up) : undefined}
        refresh={more.refresh}
        path={segments}
        typed={folderPath}
        onPath={goPath}
        pathEdit={pathEdit}
        query={query}
        onQuery={state.setQuery}
        filters={filters}
        onFilters={state.setFilters}
        searchRef={searchRef}
        searchLabel={`Search ${title}`}
        suggest={suggest}
        onTransfers={onTransfers}
        twoPanes={{ on: two, toggle: tabs.getState().toggleSides }}
      />
      {!tools ? null : (
        <Portal container={tools}>
          <FilesActionBar
            create={canCreateIn(place) ? actions.create : undefined}
            foldersOnly={!createsFiles(place)}
            undo={{
              label: undo.undo,
              redoLabel: undo.redo,
              run: () => void actions.undo(),
              redo: () => void actions.redo(),
            }}
            cut={carried ? () => actions.clip(selectedItems, true) : undefined}
            copy={carried ? () => actions.clip(selectedItems, false) : undefined}
            paste={canPasteIn(place) ? () => void actions.paste() : undefined}
            restore={
              inSystemTrash
                ? { run: selectedItems.length ? () => actions.putBack(selectedItems) : undefined }
                : undefined
            }
            emptyTrash={inSystemTrash && shown.size ? actions.emptyTrash : undefined}
            rename={one && renamable ? () => actions.rename(one) : undefined}
            trash={{
              label: removal.label,
              run:
                !inSystemTrash && trashable ? () => void actions.trash(selectedItems) : undefined,
            }}
            view={columnsShown ? "columns" : choices.view === "columns" ? "list" : choices.view}
            onView={choices.setView}
            columns={browsable(place)}
            zoom={choices.zoom}
            onZoom={choices.setZoom}
            more={<MoreRows menu={more} />}
            terminal={
              terminalAt
                ? () =>
                    void disk.openTerminal(terminalAt).catch((cause) =>
                      notify({
                        message: messageOf(cause, "The terminal couldn't open."),
                        tone: "error",
                      }),
                    )
                : undefined
            }
          />
        </Portal>
      )}
    </>
  );
});

export const PaneSidebar = memo(function PaneSidebar() {
  const { store, actions, shown } = usePane();
  const tabs = useTabsStore();
  const choices = useFilesChoices();
  const place = useBrowser((state) => state.place);
  const places = usePlacesStore((state) => state.places);
  const tags = usePlacesStore((state) => state.tags);
  const sourcePlaces = usePlacesStore((state) => state.sourcePlaces);
  return (
    <FilesSidebar
      current={place}
      places={places}
      sourcePlaces={sourcePlaces}
      onAddLocation={() => actions.addLocation()}
      tags={tags}
      macos={isMac}
      folded={choices.folded}
      onFold={choices.setFolded}
      onGo={(next, newTab) =>
        newTab ? tabs.getState().openTab(next) : store.getState().go(next, { root: true })
      }
      drop={{
        canDrop: (at, ids, copy) => canDropIn(at, draggedItems(ids, shown.current), copy),
        onDrop: (at, ids, copy) =>
          actions.dropInto(at, draggedItems(ids, shown.current), copy, dragAcross()),
      }}
      pin={{
        canDrop: (ids) => pinnable(draggedItems(ids, shown.current), sourcePlaces).length > 0,
        onDrop: (ids) => void pinFolders(pinnable(draggedItems(ids, shown.current), sourcePlaces)),
      }}
    />
  );
});

export const PaneInspector = memo(function PaneInspector({
  shown,
  hidden,
}: {
  shown: Map<string, FileItem>;
  hidden: boolean;
}) {
  const { actions } = usePane();
  const place = useBrowser((state) => state.place);
  const lead = useBrowser((state) => state.lead);
  const revision = useBrowser((state) => state.revision);
  const selectedItems = useSelectedItems(shown);
  return (
    <FileInspector
      items={selectedItems}
      lead={lead}
      from={place}
      hidden={hidden}
      revision={revision}
      onOpen={actions.open}
    />
  );
});

export const PaneFooter = memo(function PaneFooter({
  shown,
  count,
  note,
}: {
  shown: Map<string, FileItem>;
  count: number | null;
  /** What to know about the items shown, such as that there may be more. */
  note?: string;
}) {
  const place = useBrowser((state) => state.place);
  const revision = useBrowser((state) => state.revision);
  const opId = useBrowser((state) => state.opId);
  const transfer = useTransfers((state) => (opId ? state.byId[opId] : undefined));
  const selectedItems = useSelectedItems(shown);
  const free = useFreeSpace(placeFolder(place), revision);
  const selectedBytes = selectedItems.reduce((sum, item) => sum + (item.folder ? 0 : item.size), 0);
  return (
    <FilesListFooter
      count={count}
      selected={selectedItems.length}
      selectedBytes={selectedBytes}
      free={free}
      note={note}
      progress={
        transfer
          ? {
              opId: transfer.opId,
              label: transfer.label,
              doneBytes: transfer.doneBytes,
              totalBytes: transfer.totalBytes,
              item: transfer.item,
            }
          : null
      }
      onCancel={
        transfer && transfer.stoppable !== false ? () => cancelOperation(transfer.opId) : undefined
      }
    />
  );
});

export function PaneQuickLook() {
  const { store } = usePane();
  const quick = useBrowser((state) => state.quick);
  if (!quick) return null;
  return <QuickLook item={quick} onClose={() => store.getState().setQuick(null)} />;
}
