import { Globe, PanelRight } from "lucide-react";
import { useRef, useState } from "react";
import { EmptyState } from "@misty-ui/desktop";
import { newTab } from "./browserActions";
import { BrowserSearch } from "./BrowserSearch";
import { useBrowserTabs } from "./browserTabs";
import { ExtensionPopup } from "./ExtensionPopup";
import { AddExtensionDialog } from "./ExtensionsDialog";
import { useFindRequest } from "./findRequest";
import { PermissionDialog } from "./PermissionDialog";
import { HistoryDialog } from "./SavedPagesDialog";
import { useBrowserPlace } from "./useBrowserPlace";
import { useBrowserShortcuts } from "./useBrowserShortcuts";
import { useWebPageEvents } from "./useWebPageEvents";
import { WebPage } from "./WebPage";
import { useLivePage } from "./webPages";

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
