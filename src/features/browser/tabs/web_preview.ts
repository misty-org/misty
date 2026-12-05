import { invoke } from "@tauri-apps/api/core";
import { ensureWebTab, updateWebTab, webTab } from "./web_tab_store";
import { closeWebTab, wakeWebTab, webTabRoutePrefix } from "./web_tabs";
import { markPreviewView, stopPreviewing } from "./web_preview_ids";

const asked = new Map<string, string>();

function lookOnly(viewId: string, preview: boolean) {
  markPreviewView(viewId, preview);
  return invoke("browser_webview_set_preview", { request: { id: viewId, preview } }).catch(
    () => undefined,
  );
}

export async function showPreview(
  id: string,
  url: string,
  spaceId: string,
  host: HTMLElement | null,
): Promise<string> {
  const before = asked.get(id);
  asked.set(id, url);
  const tab = ensureWebTab(id, url);
  if (!tab.viewId) {
    updateWebTab(id, { url });
    if (!(await wakeWebTab(id, spaceId, host))) return "";
  } else if (before !== url) {
    updateWebTab(id, { url, loading: true, failure: undefined });
    await invoke("browser_webview_navigate", { request: { id: tab.viewId, url } }).catch(() =>
      updateWebTab(id, { loading: false }),
    );
  }
  const viewId = webTab(id)?.viewId ?? "";
  if (viewId) await lookOnly(viewId, true);
  return viewId;
}

export function keepPreview(id: string): string {
  asked.delete(id);
  stopPreviewing(id);
  const kept = webTab(id);
  if (kept && /^https?:\/\//i.test(kept.url))
    void invoke("browser_history_record", {
      request: { url: kept.url, title: kept.title, typed: false },
    }).catch(() => undefined);
  const viewId = webTab(id)?.viewId;
  if (viewId) void lookOnly(viewId, false);
  return `${webTabRoutePrefix}${id}`;
}

export function endPreview(id: string) {
  asked.delete(id);
  const viewId = webTab(id)?.viewId;
  if (viewId) void lookOnly(viewId, false);
  closeWebTab(id);
  stopPreviewing(id);
}

export function webTabOfPreview(id: string): string | undefined {
  return webTab(id)?.viewId ? asked.get(id) : undefined;
}
