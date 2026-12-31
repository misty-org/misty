import { useLayoutEffect } from "react";
import { hasBrowserWebviewSuspensions, reconcileBrowserOverlayState } from "@/features/app-windows";

const presentedHosts = new Set<string>();

export function usePresentedPageHost(pageKey: string, presented: boolean): void {
  useLayoutEffect(() => {
    if (!presented) return;
    const wasEmpty = presentedHosts.size === 0;
    presentedHosts.add(pageKey);
    document.documentElement.toggleAttribute("data-browser-page-presented", true);
    if (wasEmpty && hasBrowserWebviewSuspensions?.()) {
      reconcileBrowserOverlayState?.();
    }
    return () => {
      presentedHosts.delete(pageKey);
      document.documentElement.toggleAttribute(
        "data-browser-page-presented",
        presentedHosts.size > 0,
      );
    };
  }, [pageKey, presented]);
}
