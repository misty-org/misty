import { create } from "zustand";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { pageWorkspaceId, type AgentsPage } from "./page_workspace";

interface PagePanel {
  closed?: boolean;
  /** The chat shown last. */
  chat?: string;
}

const panels = createDeviceSettingMap<PagePanel>({
  scope: "shell.page-agents.v1",
  normalize: (stored) => {
    if (!stored || typeof stored !== "object") return undefined;
    const { closed, chat } = stored as PagePanel;
    return {
      ...(closed === true && { closed }),
      ...(typeof chat === "string" && { chat }),
    };
  },
});

/** The agents panel of a page: whether it is open, and which chat it shows. */
export function usePageAgents(page: AgentsPage | undefined, account: string) {
  const key = page && pageWorkspaceId(page, account);
  const panel = panels.useEntry(key);
  const change = (next: PagePanel) => {
    if (key) panels.set(key, (now) => ({ ...now, ...next }));
  };
  return {
    open: !panel?.closed,
    chat: panel?.chat,
    toggle: () => change({ closed: !panel?.closed }),
    show: (chat: string | undefined) => change({ chat }),
  };
}

export function openPageAgentChat(page: AgentsPage, account: string, chat: string) {
  const key = pageWorkspaceId(page, account);
  panels.set(key, (now) => ({ ...now, closed: false, chat }));
}

/** The pages the person keeps from their agents until Misty is opened again. */
export const useKeptPages = create<Partial<Record<AgentsPage, boolean>>>(() => ({}));

export const toggleKept = (page: AgentsPage) =>
  useKeptPages.setState((kept) => ({ [page]: !kept[page] }));
