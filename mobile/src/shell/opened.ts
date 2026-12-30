import type { Route } from "@react-navigation/native";
import { createContext, useContext } from "react";
import { useWindowDimensions } from "react-native";
import type { Pages } from "./pages";

/** The least width that leaves a page room to read beside the list (tablets and unfolded folding phones). */
const least = 680;

/** Whether the window has room for the tabs and an open page side by side. Adapts on rotation, split view, and unfolded foldables. */
export const useBeside = () => {
  const { width, height } = useWindowDimensions();
  return width >= least || (width > height && width >= 640);
};

/** What `PagesBeside` has open beside the list. */
export const Opened = createContext<{ first?: Route<string>; /** The list has the window whenever nothing is open. */ fills: boolean }>({ fills: false });

/** What is open beside the list, for a row to show that it is the one. On a phone nothing ever is. */
export function useOpened() {
  const { first, fills } = useContext(Opened);
  return {
    any: Boolean(first),
    /** The list is over the whole window. */
    covered: fills && !first,
    is: <Name extends keyof Pages>(name: Name, params?: Partial<Pages[Name]>) => {
      if (first?.name !== name) return false;
      const has: Record<string, unknown> = { ...first.params };
      return Object.entries(params ?? {}).every(([key, value]) => has[key] === value);
    },
  };
}
