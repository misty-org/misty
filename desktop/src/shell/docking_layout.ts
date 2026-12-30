import { create } from "zustand";
import { persist } from "zustand/middleware";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { useWorkspaceStore } from "@/features/app-windows";

export const tabSides = ["left", "right"] as const;
export type TabSide = (typeof tabSides)[number];
export interface DockingLayout {
  navigation: TabSide;
  tabs: TabSide;
}
export interface StoredDockingLayout {
  navigation: string;
  tabs: string;
}
export const defaultDockingLayout: DockingLayout = {
  navigation: "right",
  tabs: "left",
};
export function normalizeDockingLayout(layout: StoredDockingLayout): DockingLayout {
  const tabs: TabSide = layout.tabs === "right" ? "right" : "left";
  return { tabs, navigation: tabs === "left" ? "right" : "left" };
}
const storedPositions = ["left", "top", "right", "bottom"];
export function validDockingLayout(value: unknown): value is StoredDockingLayout {
  if (!value || typeof value !== "object") return false;
  const layout = value as Partial<StoredDockingLayout>;
  return (
    storedPositions.includes(layout.navigation ?? "") && storedPositions.includes(layout.tabs ?? "")
  );
}
interface DockingState {
  initialLayout: DockingLayout;
}
export const useDockingLayoutStore = create<DockingState>()(
  persist(
    (): DockingState => ({
      initialLayout: defaultDockingLayout,
    }),
    {
      name: "misty:desktop-docking:v1",
      partialize: ({ initialLayout }) => ({ initialLayout }),
      merge: (persisted, current) => {
        const saved = persisted as (Partial<DockingState> & { layout?: DockingLayout }) | null;
        const initialLayout = saved?.initialLayout ?? saved?.layout;
        return {
          ...current,
          initialLayout: validDockingLayout(initialLayout)
            ? normalizeDockingLayout(initialLayout)
            : defaultDockingLayout,
        };
      },
    },
  ),
);

const newWindowLayout = createDeviceSetting<DockingLayout>({
  scope: "docking-layout",
  defaults: defaultDockingLayout,
  normalize: (stored) =>
    validDockingLayout(stored) ? normalizeDockingLayout(stored) : defaultDockingLayout,
  seed: () => useDockingLayoutStore.getState().initialLayout,
});
newWindowLayout.subscribe((state) => {
  if (state.loaded) useDockingLayoutStore.setState({ initialLayout: state.value });
});

/** Puts the sidebar on one side of the window, in this window and new ones. */
export function setSidebarSide(tabs: TabSide) {
  const next: DockingLayout = { tabs, navigation: tabs === "left" ? "right" : "left" };
  useDockingLayoutStore.setState({ initialLayout: next });
  newWindowLayout.getState().set(next);
  useWorkspaceStore?.getState?.().setWindowDockingLayout?.(next);
}
