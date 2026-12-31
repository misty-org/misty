import { create } from "zustand";

interface LibrarySidebarHostState {
  host: HTMLDivElement | null;
}

export const useLibrarySidebarHost = create<LibrarySidebarHostState>(() => ({
  host: null,
}));

export function setLibrarySidebarHost(host: HTMLDivElement | null): void {
  useLibrarySidebarHost.setState({ host });
}
