import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/device_setting";

/**
 * Per-project trust decisions for starting language servers.
 * Misty asks once per project before running any language server because servers may execute
 * project plugins, build scripts, or macros.
 */
export const useEditorLspTrust = createDeviceSetting<Record<string, boolean>>({
  scope: "shell.editor-lsp-trust.v1",
  defaults: {},
  normalize: (raw) => {
    if (!raw || typeof raw !== "object") return {};
    const out: Record<string, boolean> = {};
    for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
      if (typeof value === "boolean") out[key] = value;
    }
    return out;
  },
});

export function isProjectLspTrusted(targetKey: string): boolean {
  return useEditorLspTrust.getState().value[targetKey] === true;
}

export function setProjectLspTrusted(targetKey: string, trusted: boolean): void {
  useEditorLspTrust.getState().set((current) => ({
    ...current,
    [targetKey]: trusted,
  }));
}

/** In-memory per-session dismissal for non-blocking LSP banners. */
export const useLspBannerDismissed = create<{
  dismissed: ReadonlySet<string>;
  dismiss(key: string): void;
  reset(key: string): void;
}>((set) => ({
  dismissed: new Set(),
  dismiss: (key) =>
    set((state) => {
      const next = new Set(state.dismissed);
      next.add(key);
      return { dismissed: next };
    }),
  reset: (key) =>
    set((state) => {
      if (!state.dismissed.has(key)) return state;
      const next = new Set(state.dismissed);
      next.delete(key);
      return { dismissed: next };
    }),
}));
