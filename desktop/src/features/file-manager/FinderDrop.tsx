import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { Portal } from "@misty/ui";
import { desktopOs } from "@/shared/platform/desktop_os";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { FileActions } from "./file_actions";
import { computerKey, landingOf, parentOf, type FilesPlace } from "./model";
import { activeTab, openTabOf, useTabsStore, type TabsState } from "./store/tabs_store";

interface Point {
  x: number;
  y: number;
}

interface Target {
  place: FilesPlace;
  element: HTMLElement;
  actions: FileActions;
}

const after = (text: string | undefined, start: string) =>
  text?.startsWith(start) ? text.slice(start.length) : undefined;

/** The folder a row or a column stands for, told from its id and the place it is shown in. */
function folderIn(here: FilesPlace, id: string | undefined, column: boolean): FilesPlace | null {
  let path: string | undefined;
  if (here.kind === "disk") path = column ? after(id, "disk:") : id;
  else if (here.kind === "computer") path = after(id, computerKey(here.device, ""));
  else if (here.kind === "source") path = after(id, `${column ? "source:" : ""}${here.source}:`);
  else return null;
  return path === undefined ? null : { ...here, path };
}

function placeIn(key: string | undefined): FilesPlace | null {
  try {
    const place = JSON.parse(key ?? "null") as FilesPlace | null;
    return typeof place?.kind === "string" ? place : null;
  } catch {
    return null;
  }
}

/** What takes a drop at this point: a sidebar place, a folder, a column or the open folder. */
export function targetAt(
  { x, y }: Point,
  state: TabsState,
  sidebar: HTMLElement | null,
): Target | null {
  const hit = document.elementFromPoint(x, y);
  if (!hit) return null;
  const within = (root: HTMLElement, mark: string) => {
    const found = hit.closest<HTMLElement>(`[${mark}]`);
    return found && root.contains(found) ? found : null;
  };
  const target = (place: FilesPlace | null, element: HTMLElement | null, actions: FileActions) =>
    place && element && landingOf(place) ? { place, element, actions } : null;

  if (sidebar?.contains(hit)) {
    const row = within(sidebar, "data-collection-place");
    return target(placeIn(row?.dataset.collectionPlace), row, activeTab(state).pane.actions);
  }
  for (const side of state.sides) {
    const { pane } = openTabOf(side);
    const area = pane.area.current;
    if (!area?.contains(hit)) continue;
    const here = pane.store.getState().place;
    const row = within(area, "data-collection-drop");
    const column = within(area, "data-collection-zone");
    return (
      target(folderIn(here, row?.dataset.collectionDrop, false), row, pane.actions) ??
      target(folderIn(here, column?.dataset.collectionZone, true), column, pane.actions) ??
      target(here, area, pane.actions)
    );
  }
  return null;
}

/** The system counts from the window's corner in its own units, which a zoomed page doesn't share. */
async function pointOf(position: Point): Promise<Point> {
  const shown = getCurrentWindow();
  const size = await shown.innerSize();
  const scale = desktopOs() === "windows" ? 1 : await shown.scaleFactor();
  if (!size.width || !size.height) return position;
  return {
    x: (position.x * window.innerWidth * scale) / size.width,
    y: (position.y * window.innerHeight * scale) / size.height,
  };
}

/** Files dragged in from Finder or another app are copied to the folder they are dropped on. */
export function FinderDrop({ sidebar }: { sidebar: HTMLElement | null }) {
  const tabs = useTabsStore();
  const [over, setOver] = useState<DOMRect | null>(null);
  const side = useRef(sidebar);
  side.current = sidebar;

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let turn = 0;
    let live = true;
    const hide = () => {
      turn += 1;
      setOver(null);
    };
    const find = async (position: Point) => {
      const mine = (turn += 1);
      const point = await pointOf(position);
      return live && mine === turn ? targetAt(point, tabs.getState(), side.current) : null;
    };
    const follow = async ({ payload }: { payload: { position: Point } }) => {
      const mine = turn + 1;
      const target = await find(payload.position);
      if (live && mine === turn) setOver(target?.element.getBoundingClientRect() ?? null);
    };
    const drop = async ({ payload }: { payload: { position: Point; paths: string[] } }) => {
      setOver(null);
      const target = await find(payload.position);
      const into = target && landingOf(target.place);
      if (!into) return;
      const already = (path: string) =>
        into.device === null && into.source === undefined && parentOf(path) === into.path;
      const paths = payload.paths.filter((path) => !already(path));
      if (paths.length) await target.actions.bring("copy", { device: null, paths }, into);
    };
    const webview = getCurrentWebview();
    const listening = [
      webview.listen<{ position: Point }>("tauri://drag-enter", (event) => void follow(event)),
      webview.listen<{ position: Point }>("tauri://drag-over", (event) => void follow(event)),
      webview.listen<{ position: Point; paths: string[] }>(
        "tauri://drag-drop",
        (event) => void drop(event),
      ),
      webview.listen("tauri://drag-leave", hide),
    ];
    return () => {
      live = false;
      for (const each of listening)
        void each.then(
          (stop) => stop(),
          () => undefined,
        );
    };
  }, [tabs]);

  if (!over) return null;
  const { left, top, width, height } = over;
  return (
    <Portal>
      <div
        aria-hidden="true"
        data-finder-drop=""
        className="pointer-reorder-indicator border border-current opacity-20"
        style={{ left, top, width, height }}
      />
    </Portal>
  );
}
