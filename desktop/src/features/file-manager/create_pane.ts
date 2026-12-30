import { createFileActions } from "./file_actions";
import type { FilesDialogs } from "./dialogs/UseFilesDialogs";
import type { FileItem, FilesPlace } from "./model";
import type { PaneAPI, ShownOrder } from "./pane_context";
import { createBrowserStore } from "./store/browser_store";
import { refreshUnwatched } from "./store/listing_cache";
import { refreshPlaces } from "./sidebar/use_files_places";
import { refreshUndo, runOperation } from "./use_operations";

/** One browser of files, which outlives its view: an operation it started goes on while another tab shows. */
export function createPane(start: FilesPlace, ask: () => FilesDialogs | null): PaneAPI {
  const store = createBrowserStore(start);
  const shown = { current: new Map<string, FileItem>() };
  const order = { current: { ids: [], perRow: 1 } as ShownOrder };
  const changed = () => {
    refreshUnwatched();
    refreshUndo();
    refreshPlaces();
    store.getState().bump();
  };
  const actions = createFileActions({
    store,
    run: (label, work, where) =>
      runOperation(label, work, where, {
        started: (opId) => store.getState().setOp(opId),
        ended: (opId) => {
          if (store.getState().opId === opId) store.getState().setOp(null);
        },
      }),
    ask,
    changed,
    next: (gone) => {
      const ids =
        order.current.ids.length === shown.current.size
          ? order.current.ids
          : [...shown.current.keys()];
      const at = ids.findIndex((id) => gone.has(id));
      return ids.slice(at).find((id) => !gone.has(id)) ?? ids[at - 1];
    },
  });
  return {
    store,
    actions,
    changed,
    shown,
    order,
    searchRef: { current: null },
    area: { current: null },
    scroll: new Map(),
  };
}
