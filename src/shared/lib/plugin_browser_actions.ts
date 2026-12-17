import { useSyncExternalStore, type ReactNode } from "react";

export type BrowserExtensionAction = {
  actionKey: string;
  panelKey: string;
  pluginKey: string;
  pluginName: string;
  id: string;
  title: string;
  icon?: string;
  ui: "components" | "html";
  entry: string;
  assets: Record<string, string>;
};

export type BrowserActionRenderer = (action: BrowserExtensionAction) => ReactNode;

const EMPTY_ACTIONS: readonly BrowserExtensionAction[] = [];
let currentActions: readonly BrowserExtensionAction[] = EMPTY_ACTIONS;
let currentRenderer: BrowserActionRenderer | null = null;
const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((listener) => listener());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function setBrowserExtensionActions(next: readonly BrowserExtensionAction[]) {
  currentActions = next;
  emit();
}

export function useBrowserExtensionActions(): readonly BrowserExtensionAction[] {
  return useSyncExternalStore(
    subscribe,
    () => currentActions,
    () => EMPTY_ACTIONS,
  );
}

export function registerBrowserActionRenderer(renderer: BrowserActionRenderer): () => void {
  currentRenderer = renderer;
  emit();
  return () => {
    if (currentRenderer === renderer) {
      currentRenderer = null;
      emit();
    }
  };
}

export function useBrowserActionRenderer(): BrowserActionRenderer | null {
  return useSyncExternalStore(
    subscribe,
    () => currentRenderer,
    () => null,
  );
}
