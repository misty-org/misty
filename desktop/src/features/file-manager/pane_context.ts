import { createContext, useContext, type RefObject } from "react";
import type { FileActions } from "./file_actions";
import type { FileItem } from "./model";
import type { BrowserStore } from "./store/browser_store";

export interface ShownOrder {
  ids: string[];
  perRow: number;
}

export interface PaneAPI {
  store: BrowserStore;
  actions: FileActions;
  changed(): void;
  shown: RefObject<Map<string, FileItem>>;
  order: RefObject<ShownOrder>;
  searchRef: RefObject<HTMLInputElement | null>;
  /** The Items area on screen, null while the tab is hidden. */
  area: RefObject<HTMLDivElement | null>;
  /** How far down the list, or each column, was scrolled when it last showed, by place. */
  scroll: Map<string, number>;
}

export const PaneContext = createContext<PaneAPI | null>(null);

export function usePane(): PaneAPI {
  const pane = useContext(PaneContext);
  if (!pane) throw new Error("Files needs its pane around it.");
  return pane;
}

export function targetsOf(pane: PaneAPI, item: FileItem): FileItem[] {
  const selected = pane.store.getState().selected;
  if (!selected.has(item.id)) return [item];
  const shown = pane.shown.current;
  return [...selected].flatMap((id) => shown.get(id) ?? []);
}
