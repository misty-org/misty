import { createContext, useContext } from "react";
import type { TerminalHandoff } from "./terminal_handoff";
import type { ShellMode } from "./shell_modes";
import type { WorkspaceView } from "@/features/app-windows";

export const BottomBarModeContext = createContext<{
  mode: ShellMode;
  terminalHandoff?: TerminalHandoff;
  terminalTitle?: HTMLElement | null;
  openSurface(target: ShellMode): void;
} | null>(null);

export const BottomBarOpenContext = createContext<(view: WorkspaceView) => void>(() => {});
export const AgentDashboardContext = createContext<{ open: boolean; show(): void } | undefined>(
  undefined,
);

export const useBottomBarOpen = () => useContext(BottomBarOpenContext);
