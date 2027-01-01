import type { DiffColorScheme } from "@misty-ui/mobile";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";

/** How changes in files are shown on this phone. */
type DiffLook = {
  /** On from the start: a phone has little room to scroll sideways. */
  wrap: boolean;
  hideWhitespace: boolean;
  colors: DiffColorScheme;
};

export const useDiffLook = create<DiffLook>()(
  persist((): DiffLook => ({ wrap: true, hideWhitespace: false, colors: "red-green" }), {
    name: "diffs",
    storage: keptOnPhone("phone"),
  }),
);
