import { noteUse, type Uses } from "@misty/work/search/search_rank";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";

type SearchState = {
  /** What was opened from the search, so it comes first the next time. */
  uses: Uses;
  note: (id: string, typed: string) => void;
};

export const useSearchUses = create<SearchState>()(
  persist(
    (set) => ({
      uses: {},
      note: (id, typed) => set(({ uses }) => ({ uses: noteUse(uses, id, typed) })),
    }),
    { name: "search-uses", storage: keptOnPhone<Pick<SearchState, "uses">>(), partialize: ({ uses }) => ({ uses }) },
  ),
);
