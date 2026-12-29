import { Globe, PanelRight } from "lucide-react";
import { useRef, useState } from "react";
import { EmptyState } from "@misty/ui";
import { newTab } from "./browser_actions";
import { BrowserSearch } from "./BrowserSearch";
import { useBrowserTabs } from "./browser_tabs";
import { ExtensionPopup } from "./ExtensionPopup";
import { AddExtensionDialog } from "./ExtensionsDialog";
import { useFindRequest } from "./find_request";
import { PermissionDialog } from "./PermissionDialog";
import { HistoryDialog } from "./SavedPagesDialog";
import { useBrowserPlace } from "./use_browser_place";
import { useBrowserShortcuts } from "./use_browser_shortcuts";
import { useWebPageEvents } from "./use_web_page_events";
import { WebPage } from "./WebPage";
import { useLivePage } from "./web_pages";

/**
 * The Browser page: the open web page, filling its pane. Its tabs are in the sidebar, and are the
 * same ones the toolkit shows beside a chat, so only the place on screen last draws them.
 */
export function BrowserPage() {
  const root = useRef<HTMLElement>(null);
  const place = useBrowserPlace(root);
  return (
    <section ref={root} className="flex min-h-0 min-w-0 flex-1" aria-label="Browser">
      {place.held ? (
        <OpenPage />
      ) : place.elsewhere ? (
        <EmptyState
          icon={PanelRight}
          title="Your tabs are open beside a chat"
          action={{ label: "Show them here", onClick: place.take }}
        />
      ) : null}
    </section>
  );
}

function OpenPage() {
  const root = useRef<HTMLDivElement>(null);
  const tab = useBrowserTabs((state) => state.tabs.find((item) => item.id === state.active));
  const { view } = useLivePage(tab?.id ?? null);
  const [history, setHistory] = useState(false);
  useWebPageEvents(tab);
  useBrowserShortcuts(root, {
    find: () => useFindRequest.getState().ask(),
    history: () => setHistory(true),
  });
  return (
    <div
      ref={root}
      data-browser-shortcuts={view || "start"}
      className="flex min-h-0 min-w-0 flex-1"
    >
      {tab ? (
        <WebPage key={tab.id} id={tab.id} />
      ) : (
        <EmptyState
          icon={Globe}
          title="Open a tab to begin"
          action={{ label: "New tab", onClick: () => newTab() }}
        />
      )}
      <BrowserSearch />
      <ExtensionPopup />
      <AddExtensionDialog />
      <PermissionDialog view={view} />
      {history ? <HistoryDialog onClose={() => setHistory(false)} /> : null}
    </div>
  );
}
