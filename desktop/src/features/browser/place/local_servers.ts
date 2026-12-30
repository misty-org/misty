import { create } from "zustand";
import { addTab, showTab, useBrowserTabs } from "./browser_tabs";

export interface LocalServerEntry {
  origin: string;
  host: string;
  port: number;
  terminalId: string;
  label?: string;
  detectedAt: number;
}

interface LocalServersState {
  byTerminal: Record<string, LocalServerEntry[]>;
}

export const useLocalServers = create<LocalServersState>(() => ({
  byTerminal: {},
}));

export function reportLocalServers(terminalId: string, entries: LocalServerEntry[]) {
  useLocalServers.setState((state) => {
    const existing = state.byTerminal[terminalId];
    if (
      existing &&
      existing.length === entries.length &&
      existing.every(
        (item, index) =>
          item.origin === entries[index]?.origin && item.label === entries[index]?.label,
      )
    ) {
      return state;
    }
    if (!entries.length) {
      if (!existing) return state;
      const { [terminalId]: _gone, ...rest } = state.byTerminal;
      return { byTerminal: rest };
    }
    return { byTerminal: { ...state.byTerminal, [terminalId]: entries } };
  });
}

export function forgetLocalServerTerminal(terminalId: string) {
  useLocalServers.setState((state) => {
    if (!(terminalId in state.byTerminal)) return state;
    const { [terminalId]: _gone, ...rest } = state.byTerminal;
    return { byTerminal: rest };
  });
}

function normalizedHref(raw: string): string {
  try {
    return new URL(raw).href;
  } catch {
    return raw;
  }
}

/** Opens a local dev server URL in Misty's personal Browser, reusing a matching open tab if present. */
export function openLocalUrlInBrowser(url: string): string {
  const target = normalizedHref(url);
  const { tabs } = useBrowserTabs.getState();
  const existing = tabs.find((tab) => !tab.private && normalizedHref(tab.url) === target);
  if (existing) {
    showTab(existing.id);
    return existing.id;
  }
  return addTab(target);
}
