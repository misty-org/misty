import type { ReactNode } from "react";
import { create } from "zustand";

export type ToolkitExtraPane = "plugins";

export interface ToolkitExtraHost {
  hasPluginPanels: boolean;
  render(pane: ToolkitExtraPane, onClose: () => void): ReactNode;
}

interface ToolkitExtraState {
  host: ToolkitExtraHost | null;
}

export const useToolkitExtraHost = create<ToolkitExtraState>(() => ({ host: null }));

export function setToolkitExtraHost(host: ToolkitExtraHost | null): void {
  useToolkitExtraHost.setState({ host });
}

export function isToolkitExtraPane(pane: string): pane is ToolkitExtraPane {
  return pane === "plugins";
}
