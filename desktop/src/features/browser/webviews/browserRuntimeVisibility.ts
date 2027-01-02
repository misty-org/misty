import { invoke } from "@tauri-apps/api/core";
import {
  desiredVisibleRuntimeIds,
  enqueue,
  hideRequest,
  returnKeyboardToPage,
  setBrowserPagePresented,
  visibleRuntimeIds,
} from "@app/windows";
import {
  cancelDeferredHide,
  completeHandoff,
  deferHideUntilHandoff,
  markBrowserPerf,
} from "@app/windows";

export async function presentReconciledPage(id: string): Promise<void> {
  markBrowserPerf(id, "reconciled");
  if (!desiredVisibleRuntimeIds.has(id)) {
    visibleRuntimeIds.delete(id);
    setBrowserPagePresented(id, false);
    await invoke("browser_webview_hide", { request: hideRequest(id) }).catch(() => undefined);
    return;
  }
  const wasAway = !visibleRuntimeIds.has(id);
  visibleRuntimeIds.add(id);
  markBrowserPerf(id, "presented");
  setBrowserPagePresented(id, true);
  completeHandoff(id);
  if (wasAway) returnKeyboardToPage();
}

/** `replaced` means another tab takes its place, so it stays up until that one has drawn. */
export function hideBrowserRuntime(id: string, graceMs = 0, replaced = false): Promise<void> {
  desiredVisibleRuntimeIds.delete(id);
  visibleRuntimeIds.delete(id);
  if (graceMs > 0) {
    markBrowserPerf(id, "old page waiting to hand off", true);
    return new Promise<void>((resolve) => {
      deferHideUntilHandoff(id, () => {
        if (desiredVisibleRuntimeIds.has(id)) return resolve();
        void enqueue(id, async () => {
          if (desiredVisibleRuntimeIds.has(id)) return;
          setBrowserPagePresented(id, false);
          await invoke("browser_webview_hide", { request: hideRequest(id) }).catch(() => undefined);
        }).then(resolve);
      });
    });
  }
  cancelDeferredHide(id);
  setBrowserPagePresented(id, false);
  return enqueue(id, async () => {
    if (desiredVisibleRuntimeIds.has(id)) return;
    await invoke("browser_webview_hide", { request: { ...hideRequest(id), replaced } }).catch(
      () => undefined,
    );
  });
}
