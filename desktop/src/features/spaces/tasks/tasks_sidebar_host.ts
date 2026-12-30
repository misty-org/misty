import type { ReactNode } from "react";
import { create } from "zustand";

interface TasksSidebarHostState {
  host: HTMLDivElement | null;
  top: ReactNode;
}

export const useTasksSidebarHost = create<TasksSidebarHostState>(() => ({
  host: null,
  top: null,
}));

export function setTasksSidebarHost(host: HTMLDivElement | null, top: ReactNode = null): void {
  useTasksSidebarHost.setState({ host, top });
}
