import { create } from "zustand";
import type { CodePlace } from "./lsp_replies";

export interface FoundPlaces {
  title: string;
  places: readonly CodePlace[];
}

/** What was last looked up in each view, which stays listed while the person goes through it. */
export const useFoundPlaces = create<{ byView: ReadonlyMap<string, FoundPlaces> }>(() => ({
  byView: new Map(),
}));

export function showFoundPlaces(viewKey: string, found: FoundPlaces | undefined) {
  useFoundPlaces.setState(({ byView }) => {
    const next = new Map(byView);
    if (found) next.set(viewKey, found);
    else next.delete(viewKey);
    return { byView: next };
  });
}
