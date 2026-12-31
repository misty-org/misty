import { useMemo } from "react";
import {
  normalizeDockingLayout,
  useDockingLayoutStore,
  validDockingLayout,
} from "@/shell/dockingLayout";
import { useWorkspaceStore } from "@/features/app-windows/tabs/useWorkspaceStore";

export function useWindowDockingLayout() {
  const layout = useWorkspaceStore((state) => state.dockingLayout);
  const initialLayout = useDockingLayoutStore((state) => state.initialLayout);
  const chosen = validDockingLayout(layout) ? layout : initialLayout;
  return useMemo(
    () => normalizeDockingLayout(chosen),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [chosen.navigation, chosen.tabs],
  );
}
