import { useLayoutEffect } from "react";

type Views = Map<string, Set<() => void>>;

// Only mounted views of this local path are notified. No paths, drafts, or
// terminal data are published to Space events or persisted by this helper.
const views: Views = new Map();
const liveViews: Views = new Map();

function useViews(of: Views, folder: string | readonly string[], reload: () => void) {
  useLayoutEffect(() => {
    const roots = new Set(typeof folder === "string" ? [folder] : folder);
    roots.delete("");
    for (const root of roots) {
      const subscribers = of.get(root) ?? new Set<() => void>();
      subscribers.add(reload);
      of.set(root, subscribers);
    }
    return () => {
      for (const root of roots) {
        const subscribers = of.get(root);
        subscribers?.delete(reload);
        if (!subscribers?.size) of.delete(root);
      }
    };
  }, [of, folder, reload]);
}

function tell(of: Views, folder: string) {
  for (const refresh of [...(of.get(folder) ?? [])]) refresh();
}

/** Misty changed this checkout, so what was being prepared from it starts over. */
export function useCheckoutUpdates(folder: string | readonly string[], reload: () => void) {
  useViews(views, folder, reload);
}

export function checkoutChanged(folder: string) {
  tell(views, folder);
}

/**
 * Something changed on disk: a terminal, an agent, a save or another app. It can happen every
 * second, so what listens updates in place and leaves dialogs, selections and scrolling alone.
 */
export function useLiveCheckout(folder: string, reload: () => void) {
  useViews(liveViews, folder, reload);
}

export function checkoutFilesChanged(folder: string) {
  tell(liveViews, folder);
}
