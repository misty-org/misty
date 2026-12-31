import { createContext, useContext } from "react";
import type { ShellMode } from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import type { RailSection } from "@/desktop/shell/DesktopLayout/navbar/useShellNavigation";
import type { WorkspaceView } from "@/features/app-windows";

export const BottomBarModeContext = createContext<{
  mode: ShellMode;
  section?: RailSection;
  openSurface(target: ShellMode): void;
} | null>(null);

export const BottomBarOpenContext = createContext<(view: WorkspaceView) => void>(() => {});
export const AgentDashboardContext = createContext<{ open: boolean; show(): void } | undefined>(
  undefined,
);

export const useBottomBarOpen = () => useContext(BottomBarOpenContext);
