import { createContext, useContext } from "react";
import { createStore, useStore, type StoreApi } from "zustand";
import type { FilesPlace } from "@/features/file-manager/model";
import type { PaneAPI } from "@/features/file-manager/pane_context";
import type { SavedTabs } from "./saved_tabs";

export interface FilesTab {
  id: string;
  place: FilesPlace;
  pane: PaneAPI;
}

/** One of the two panes: its tabs, and the one that shows. */
export interface FilesSide {
  id: string;
  tabs: FilesTab[];
  open: string;
}

export interface TabsState {
  /** One pane, or two side by side. */
  sides: FilesSide[];
  /** The pane the toolbar, sidebar, inspector and keyboard follow. */
  active: string;
  /** The left pane's share of the width, in percent. */
  split: number;
  /** The tabs closed last, newest first. */
  closed: FilesTab[];
  /** Goes up when the keyboard should move to the active pane's items. */
  focus: number;
  openTab(place?: FilesPlace): void;
  /** Shows a tab. A drag that rests on it leaves the pane it came from active. */
  showTab(id: string, options?: { activate?: boolean }): void;
  stepTab(direction: 1 | -1): void;
  /** Closes a tab, or its pane when it is the last one there. False when nothing is left to close. */
  closeTab(id?: string): boolean;
  closeOthers(id?: string): void;
  reopenTab(): void;
  moveTab(id: string, index: number): void;
  activate(side: string): void;
  /** Moves the keyboard to the active pane's items. */
  focusItems(): void;
  switchSide(): void;
  toggleSides(): void;
  closeSide(id: string): void;
  setSplit(split: number): void;
}

const KEPT_CLOSED = 10;
export const EVEN_SPLIT = 50;

export const openTabOf = (side: FilesSide): FilesTab =>
  side.tabs.find((tab) => tab.id === side.open) ?? side.tabs[0];
export const activeSide = (state: TabsState): FilesSide =>
  state.sides.find((side) => side.id === state.active) ?? state.sides[0];
export const activeTab = (state: TabsState): FilesTab => openTabOf(activeSide(state));
export const otherSide = (state: TabsState): FilesSide | undefined =>
  state.sides.find((side) => side.id !== activeSide(state).id);

export function createTabsStore({
  start,
  saved,
  makePane,
}: {
  start: FilesPlace;
  saved: SavedTabs | null;
  makePane(start: FilesPlace): PaneAPI;
}) {
  let made = 0;
  return createStore<TabsState>((set, get) => {
    const makeTab = (place: FilesPlace): FilesTab => {
      const id = `tab-${(made += 1)}`;
      const pane = makePane(place);
      pane.store.subscribe((now, before) => {
        if (now.place !== before.place) placed(id, now.place);
      });
      return { id, place, pane };
    };
    const makeSide = (places: FilesPlace[], open = 0): FilesSide => {
      const tabs = places.map(makeTab);
      return { id: `side-${(made += 1)}`, tabs, open: (tabs[open] ?? tabs[0]).id };
    };
    const change = (id: string, next: (side: FilesSide) => FilesSide) =>
      get().sides.map((side) => (side.id === id ? next(side) : side));
    const placed = (id: string, place: FilesPlace) => {
      const side = get().sides.find((each) => each.tabs.some((tab) => tab.id === id));
      if (!side) return;
      const tabs = side.tabs.map((tab) => (tab.id === id ? { ...tab, place } : tab));
      set({ sides: change(side.id, (each) => ({ ...each, tabs })) });
    };
    const shut = (tabs: FilesTab[]) =>
      [
        ...[...tabs].reverse().map((tab) => ({ ...tab, place: tab.pane.store.getState().place })),
        ...get().closed,
      ].slice(0, KEPT_CLOSED);
    const add = (tab: FilesTab, closed = get().closed) => {
      const side = activeSide(get());
      const at = side.tabs.findIndex((each) => each.id === side.open) + 1;
      const tabs = [...side.tabs.slice(0, at), tab, ...side.tabs.slice(at)];
      set({
        sides: change(side.id, (each) => ({ ...each, tabs, open: tab.id })),
        closed,
        focus: get().focus + 1,
      });
    };
    const sideOf = (id: string) =>
      get().sides.find((side) => side.tabs.some((tab) => tab.id === id));

    const sides = saved
      ? saved.sides.map((side) => makeSide(side.places, side.open))
      : [makeSide([start])];
    return {
      sides,
      active: (sides[saved?.active ?? 0] ?? sides[0]).id,
      split: saved?.split ?? EVEN_SPLIT,
      closed: [],
      focus: 0,
      openTab: (place) => add(makeTab(place ?? activeTab(get()).place)),
      showTab: (id, options) => {
        const side = sideOf(id);
        if (!side) return;
        const active = options?.activate === false ? get().active : side.id;
        if (side.open === id && active === get().active) return;
        set({ sides: change(side.id, (each) => ({ ...each, open: id })), active });
      },
      stepTab: (direction) => {
        const { tabs, open } = activeSide(get());
        if (tabs.length < 2) return;
        const at = tabs.findIndex((tab) => tab.id === open);
        get().showTab(tabs[(at + direction + tabs.length) % tabs.length].id);
        set({ focus: get().focus + 1 });
      },
      closeTab: (id = activeTab(get()).id) => {
        const side = sideOf(id);
        if (!side) return false;
        if (side.tabs.length === 1) {
          if (get().sides.length === 1) return false;
          get().closeSide(side.id);
          return true;
        }
        const at = side.tabs.findIndex((tab) => tab.id === id);
        const tabs = side.tabs.filter((tab) => tab.id !== id);
        const open = side.open === id ? tabs[Math.max(0, at - 1)].id : side.open;
        set({
          closed: shut([side.tabs[at]]),
          sides: change(side.id, (each) => ({ ...each, tabs, open })),
          focus: get().focus + 1,
        });
        return true;
      },
      closeOthers: (id = activeTab(get()).id) => {
        const side = sideOf(id);
        if (!side || side.tabs.length < 2) return;
        set({
          closed: shut(side.tabs.filter((tab) => tab.id !== id)),
          sides: change(side.id, (each) => ({
            ...each,
            tabs: each.tabs.filter((tab) => tab.id === id),
            open: id,
          })),
          focus: get().focus + 1,
        });
      },
      reopenTab: () => {
        const [last, ...closed] = get().closed;
        if (last) add(last, closed);
      },
      moveTab: (id, index) => {
        const side = sideOf(id);
        const tab = side?.tabs.find((each) => each.id === id);
        if (!side || !tab) return;
        const tabs = side.tabs.filter((each) => each.id !== id);
        tabs.splice(index, 0, tab);
        set({ sides: change(side.id, (each) => ({ ...each, tabs })) });
      },
      activate: (side) => {
        if (get().active !== side) set({ active: side });
      },
      focusItems: () => set({ focus: get().focus + 1 }),
      switchSide: () => {
        const other = otherSide(get());
        if (other) set({ active: other.id, focus: get().focus + 1 });
      },
      toggleSides: () => {
        const other = otherSide(get());
        if (other) return get().closeSide(other.id);
        const side = makeSide([activeTab(get()).place]);
        set({ sides: [...get().sides, side], active: side.id, focus: get().focus + 1 });
      },
      closeSide: (id) => {
        const { sides: now } = get();
        const side = now.find((each) => each.id === id);
        const rest = now.filter((each) => each.id !== id);
        if (!side || !rest.length) return;
        set({ closed: shut(side.tabs), sides: rest, active: rest[0].id, focus: get().focus + 1 });
      },
      setSplit: (split) => {
        if (Math.abs(get().split - split) > 0.1) set({ split });
      },
    };
  });
}

export type TabsStore = StoreApi<TabsState>;

export const TabsContext = createContext<TabsStore | null>(null);

export function useTabsStore(): TabsStore {
  const store = useContext(TabsContext);
  if (!store) throw new Error("Files needs its tabs around it.");
  return store;
}

export function useTabs<T>(selector: (state: TabsState) => T): T {
  return useStore(useTabsStore(), selector);
}
