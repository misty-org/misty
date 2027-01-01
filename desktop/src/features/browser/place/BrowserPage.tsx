import { Globe, PanelRight } from "lucide-react";
import { useRef, useState, type ReactNode } from "react";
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

/** A page an agent has open, in place of the person's own tab. */
export interface AgentPageShown {
  page: ReactNode;
  close(): void;
}

/**
 * The Browser page: the open web page, filling its pane. Its tabs are in the sidebar, and are the
 * same ones the toolkit shows beside a chat, so only the place on screen last draws them.
 */
export function BrowserPage({ agent }: { agent?: AgentPageShown }) {
  const root = useRef<HTMLElement>(null);
  const place = useBrowserPlace(root);
  return (
    <section ref={root} className="flex min-h-0 min-w-0 flex-1" aria-label="Browser">
      {place.held || agent ? (
        <OpenPage agent={agent} />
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

function OpenPage({ agent }: { agent?: AgentPageShown }) {
  const root = useRef<HTMLDivElement>(null);
  const own = useBrowserTabs((state) => state.tabs.find((item) => item.id === state.active));
  const tab = agent ? undefined : own;
  const { view } = useLivePage(tab?.id ?? null);
  const [history, setHistory] = useState(false);
  useWebPageEvents(tab);
  useBrowserShortcuts(root, {
    find: () => useFindRequest.getState().ask(),
    history: () => setHistory(true),
    closeAgentPage: () => agent?.close(),
  });
  return (
    <div
      ref={root}
      data-browser-shortcuts={view || "start"}
      className="flex min-h-0 min-w-0 flex-1"
    >
      {agent ? (
        agent.page
      ) : tab ? (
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
