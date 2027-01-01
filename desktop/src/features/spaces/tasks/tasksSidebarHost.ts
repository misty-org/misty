import { create } from "zustand";

/** Where the window's sidebar holds the Tasks page's places. */
export const useTasksSidebarHost = create<{ host: HTMLDivElement | null }>(() => ({ host: null }));

export function setTasksSidebarHost(host: HTMLDivElement | null): void {
  useTasksSidebarHost.setState({ host });
}
