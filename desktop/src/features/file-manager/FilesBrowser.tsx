// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { useCallback, useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { Dialog, DialogBody, DialogContent, DialogTitle, PaneLoading, Portal } from "@misty/ui";
import { disk } from "@/features/file-access";
import { useReportPageTravel } from "@/features/app-windows";
import { createPane } from "./create_pane";
import { FilesDialogsHost, type FilesDialogs } from "./dialogs/UseFilesDialogs";
import { fail } from "./file_actions";
import { FilesFrame } from "./FilesFrame";
import { FinderDrop } from "./transfers/FinderDrop";
import { PaneSidebar } from "./FilesPaneParts";
import { FilesSides } from "./FilesSides";
import type { FilesPlace } from "./model";
import { useFollowOpenPane } from "./open_place";
import { PaneContext } from "./pane_context";
import { BrowserStoreContext } from "./store/browser_store";
import { useSavedTabs } from "./store/saved_tabs";
import { activeTab, createTabsStore, TabsContext, useTabs } from "./store/tabs_store";
import { TransfersView } from "./transfers/TransfersView";
import { useFilesCommands } from "./use_files_commands";
import { useLoadPlaces } from "./sidebar/use_files_places";
import { useKeptTabs } from "./tabs/use_kept_tabs";
import { useTabShortcuts } from "./tabs/use_tab_shortcuts";

const COLUMN = "[data-slot='column-browser-column'][data-active]";

function Browser({ onDialogs }: { onDialogs(dialogs: FilesDialogs | null): void }) {
  const [transfers, setTransfers] = useState(false);
  const openTransfers = useCallback(() => setTransfers(true), []);
  const panes = useTabs((state) => state.sides.length);
  const pane = useTabs((state) => activeTab(state).pane);
  const focus = useTabs((state) => state.focus);
  useLoadPlaces();
  useFollowOpenPane(pane);
  useReportPageTravel({
    canBack: useStore(pane.store, (state) => state.at > 0),
    canForward: useStore(pane.store, (state) => state.at < state.history.length - 1),
    go: (delta) => (delta < 0 ? pane.store.getState().back() : pane.store.getState().forward()),
  });

  const latest = useRef(pane);
  latest.current = pane;
  useEffect(() => {
    if (!focus) return;
    const area = latest.current.area.current;
    (area?.querySelector<HTMLElement>(COLUMN) ?? area)?.focus({ preventScroll: true });
  }, [focus]);

  const trashFound = useCallback(async (paths: string[]) => {
    try {
      await disk.trash(paths);
    } catch (cause) {
      fail(cause, "Couldn't move it to the Trash.");
    } finally {
      latest.current.changed();
    }
  }, []);

  return (
    <BrowserStoreContext.Provider value={pane.store}>
      <PaneContext.Provider value={pane}>
        <FilesFrame panes={panes}>
          {(slots) => (
            <>
              <FilesSides slots={slots} onTransfers={openTransfers} />
              {slots.sidebar ? (
                <Portal container={slots.sidebar}>
                  <PaneSidebar />
                </Portal>
              ) : null}
              <FinderDrop sidebar={slots.sidebar} />
            </>
          )}
        </FilesFrame>
        <FilesDialogsHost onReady={onDialogs} trash={trashFound} apply={pane.actions.applyPlan} />
        <Dialog open={transfers} onOpenChange={setTransfers}>
          <DialogContent size="media" hideClose aria-describedby={undefined}>
            <DialogTitle className="sr-only">Transfers</DialogTitle>
            <DialogBody>
              <TransfersView onClose={() => setTransfers(false)} />
            </DialogBody>
          </DialogContent>
        </Dialog>
      </PaneContext.Provider>
    </BrowserStoreContext.Provider>
  );
}

function RestoredBrowser({ start }: { start: FilesPlace }) {
  const dialogs = useRef<FilesDialogs | null>(null);
  const [tabs] = useState(() =>
    createTabsStore({
      start,
      saved: useSavedTabs.getState().value,
      makePane: (place) => createPane(place, () => dialogs.current),
    }),
  );
  const onDialogs = useCallback((next: FilesDialogs | null) => {
    dialogs.current = next;
  }, []);
  useKeptTabs(tabs);
  useTabShortcuts(tabs);
  useFilesCommands(tabs);
  return (
    <TabsContext.Provider value={tabs}>
      <Browser onDialogs={onDialogs} />
    </TabsContext.Provider>
  );
}

/** Files, in the tabs and panes it had last time. The first time it opens at `start`. */
export function FilesBrowser({ start }: { start: FilesPlace }) {
  const ready = useSavedTabs((state) => state.loaded);
  if (!ready) return <PaneLoading label="Opening Files" what="Files" />;
  return <RestoredBrowser start={start} />;
}
