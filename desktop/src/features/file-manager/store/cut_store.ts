import { create } from "zustand";

/** The items cut last. Every tab and pane shares them, as there is one clipboard. */
export const useCut = create<{ ids: ReadonlySet<string> }>(() => ({ ids: new Set() }));

export const setCut = (ids: readonly string[]) => useCut.setState({ ids: new Set(ids) });
