import { useLayoutEffect } from "react";

// Only mounted views of this local path are notified. No paths, drafts, or
// terminal data are published to Space events or persisted by this helper.
const views = new Map<string, Set<() => void>>();

export function useCheckoutUpdates(folder: string | readonly string[], reload: () => void) {
  useLayoutEffect(() => {
    const roots = new Set(typeof folder === "string" ? [folder] : folder);
    roots.delete("");
    for (const root of roots) {
      const subscribers = views.get(root) ?? new Set<() => void>();
      subscribers.add(reload);
      views.set(root, subscribers);
    }
    return () => {
      for (const root of roots) {
        const subscribers = views.get(root);
        subscribers?.delete(reload);
        if (!subscribers?.size) views.delete(root);
      }
    };
  }, [folder, reload]);
}

export function checkoutChanged(folder: string) {
  for (const refresh of [...(views.get(folder) ?? [])]) refresh();
}

export function committedBeforePushFailed(error: unknown): string | undefined {
  if (
    typeof error === "object" &&
    error &&
    "pushError" in error &&
    typeof error.pushError === "string"
  ) {
    return error.pushError.trim() || "The remote rejected the push.";
  }
}
