import { createFileActions } from "./fileActions";
import type { FilesDialogs } from "./dialogs/UseFilesDialogs";
import type { FileItem, FilesPlace } from "./model";
import type { PaneAPI, ShownOrder } from "./paneContext";
import { createBrowserStore } from "./store/browserStore";
import { refreshUnwatched } from "./store/listingCache";
import { refreshPlaces } from "./sidebar/useFilesPlaces";
import { refreshUndo, runOperation } from "./useOperations";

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
