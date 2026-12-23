import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Globe } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { BrowserFind, EmptyState, ErrorState, PageStage } from "@misty/ui";
import { useBrowserRuntimeStore } from "@/features/app-windows";
import { browserSearchUrl } from "@/features/browser/browser_search";
import { parseChromeWebStorePage } from "@/features/browser/use_cef_browser";
import { useBrowserFind } from "@/features/browser/use_browser_find";
import { usePresentedPageHost } from "@/features/browser/webviews/presented_page_host";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { BrowserSearch } from "./BrowserSearch";
import { useBrowserShortcuts } from "./use_browser_shortcuts";
import { searchEngine } from "./browser_actions";
import { addTab, useBrowserTabs } from "./browser_tabs";
import { ExtensionPopup } from "./ExtensionPopup";
import { AddExtensionDialog } from "./ExtensionsDialog";
import { addExtension, removeExtension, useExtensions } from "./extensions";
import { useFindRequest } from "./find_request";
import { PermissionDialog } from "./PermissionDialog";
import { HistoryDialog } from "./SavedPagesDialog";
import { usePageGeometry, webPageKey } from "./use_page_geometry";
import { shownAddress } from "./web_address";
import { pageScope, reloadPage, useLivePage, wakePage } from "./web_pages";

function WebPage({ id }: { id: string }) {
  const host = useRef<HTMLDivElement>(null);
  const page = useLivePage(id);
  const url = useBrowserTabs((state) => state.tabs.find((tab) => tab.id === id)?.url ?? "");
  const owner = useBrowserTabs((state) => state.owner);
  const problem = page.problem;
  const { view, failure } = page;
  const placed = Boolean(view) && !page.creating && !failure;
  const presented = useBrowserRuntimeStore((state) =>
    Boolean(view && state.presented[webPageKey(view)]),
  );
  usePresentedPageHost(webPageKey(view), placed && presented);
  usePageGeometry(host, placed ? view : "");
  useEffect(() => {
    if (url && !view && !problem) void wakePage(id, host.current);
  }, [id, url, view, problem]);

  const find = useBrowserFind(owner, view, placed, view ? pageScope(view) : undefined);
  const findNow = useRef(find.open);
  findNow.current = find.open;
  const asked = useFindRequest((state) => state.asked);
  const seen = useRef(asked);
  useEffect(() => {
    if (seen.current === asked) return;
    seen.current = asked;
    findNow.current?.();
  }, [asked]);

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      {find.panel ? <BrowserFind {...find.panel} /> : null}
      <PageStage hostRef={host} placed={placed} presented={placed && presented}>
        {failure ? (
          <ErrorState
            title={
              failure.crashed
                ? "This page stopped working"
                : failure.offline
                  ? "You're offline"
                  : "This page couldn't open"
            }
            line={
              failure.crashed
                ? "Load it again to continue."
                : failure.offline
                  ? "Check your connection, then try again."
                  : `${shownAddress(failure.url)} didn't answer. ${failure.message}`
            }
            action={{ label: "Try again", onClick: () => reloadPage(id) }}
          />
        ) : problem && !view ? (
          <ErrorState
            title="This page couldn't open"
            line={problem}
            action={{ label: "Try again", onClick: () => void wakePage(id, host.current) }}
          />
        ) : null}
      </PageStage>
    </div>
  );
}

/** The Browser: the open web page, filling its pane. Its tabs live in the sidebar. */
export function BrowserPage() {
  const tab = useBrowserTabs((state) => state.tabs.find((item) => item.id === state.active));
  const live = useLivePage(tab?.id ?? null);
  const view = live.view;
  const extensions = useExtensions((state) => state.items);
  const addingId = useExtensions((state) => state.addingId);
  const [history, setHistory] = useState(false);
  useBrowserShortcuts({
    find: () => useFindRequest.getState().ask(),
    history: () => setHistory(true),
  });
  useEffect(() => {
    if (!hasTauriInternals() || !view || !parseChromeWebStorePage(tab?.url)) return;
    const installed = extensions
      .filter((item) => item.enabled && !item.missing)
      .map((item) => item.id);
    void invoke("browser_webstore_sync_state", {
      tabId: view,
      installed,
      adding: addingId,
    }).catch(() => undefined);
  }, [view, tab?.url, live.loading, extensions, addingId]);
  useEffect(() => {
    if (!hasTauriInternals() || !view) return;
    let active = true;
    const stop = listen<{ id: string; action: "install" | "uninstall"; storeId: string }>(
      "misty://browser-webstore-action",
      ({ payload }) => {
        if (!active || payload.id !== view) return;
        if (payload.action === "install") void addExtension(payload.storeId);
        else if (payload.action === "uninstall") void removeExtension(payload.storeId);
      },
    );
    return () => {
      active = false;
      void stop.then((end) => end()).catch(() => undefined);
    };
  }, [view]);
  useEffect(() => {
    if (!hasTauriInternals() || !view) return;
    const stop = listen<{ id: string; text: string }>("misty://browser-search", ({ payload }) => {
      const url = browserSearchUrl(payload.text, searchEngine());
      if (payload.id === view && url)
        addTab(url, { after: useBrowserTabs.getState().active ?? undefined });
    });
    return () => void stop.then((end) => end()).catch(() => undefined);
  }, [view]);
  return (
    <div data-browser-shortcuts={view || "start"} className="flex min-h-0 min-w-0 flex-1">
      {tab ? (
        <WebPage key={tab.id} id={tab.id} />
      ) : (
        <EmptyState icon={Globe} title="Open a browser tab to begin" />
      )}
      <BrowserSearch />
      <ExtensionPopup />
      <AddExtensionDialog />
      <PermissionDialog view={view} />
      {history ? <HistoryDialog onClose={() => setHistory(false)} /> : null}
    </div>
  );
}
