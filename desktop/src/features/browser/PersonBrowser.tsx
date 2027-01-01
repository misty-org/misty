import { Globe, PanelRight } from "lucide-react";
import { useRef, useState } from "react";
import { EmptyState } from "@misty-ui/desktop";
import { newTab } from "./place/browserActions";
import type { BrowserDialog } from "./place/BrowserMenu";
import { BrowserSearch } from "./place/BrowserSearch";
import { useBrowserTabs } from "./place/browserTabs";
import { BrowserToolbar } from "./place/BrowserToolbar";
import { ExtensionPopup } from "./place/ExtensionPopup";
import { AddExtensionDialog } from "./place/ExtensionsDialog";
import { FavoritesBar } from "./place/FavoritesBar";
import { useFindRequest } from "./place/findRequest";
import { PermissionDialog } from "./place/PermissionDialog";
import { useBrowserPlace } from "./place/useBrowserPlace";
import { leaveAgentPages } from "./place/agentPages";
import { useBrowserShortcuts } from "./place/useBrowserShortcuts";
import { useWebPageEvents } from "./place/useWebPageEvents";
import { WebPage } from "./place/WebPage";
import { useLivePage } from "./place/webPages";

/**
 * The person's own browser, in the toolkit beside a chat: their tabs with their profiles,
 * extensions, favorites and sign-ins. The tabs themselves are in the toolkit's strip.
 */
export function PersonBrowser() {
  const root = useRef<HTMLElement>(null);
  const place = useBrowserPlace(root);
  return (
    <section ref={root} className="flex min-h-0 min-w-0 flex-1 flex-col" aria-label="Browser">
      {place.held ? (
        <OpenBrowser />
      ) : place.elsewhere ? (
        <EmptyState
          icon={PanelRight}
          title="Your tabs are open beside another chat"
          action={{ label: "Show them here", onClick: place.take }}
        />
      ) : null}
    </section>
  );
}

function OpenBrowser() {
  const root = useRef<HTMLDivElement>(null);
  const tab = useBrowserTabs((state) => state.tabs.find((item) => item.id === state.active));
  const { view } = useLivePage(tab?.id ?? null);
  const [dialog, setDialog] = useState<BrowserDialog | null>(null);
  useWebPageEvents(tab);
  useBrowserShortcuts(root, {
    find: () => useFindRequest.getState().ask(),
    history: () => setDialog("history"),
    closeAgentPage: leaveAgentPages,
  });
  return (
    <div
      ref={root}
      data-browser-shortcuts={view || "start"}
      className="flex min-h-0 min-w-0 flex-1 flex-col"
    >
      <BrowserToolbar tab={tab} dialog={dialog} onDialog={setDialog} />
      <FavoritesBar tab={tab} />
      <div className="relative flex min-h-0 min-w-0 flex-1 border-t">
        {tab ? (
          <WebPage key={tab.id} id={tab.id} />
        ) : (
          <EmptyState
            icon={Globe}
            title="Open a tab to begin"
            action={{ label: "New tab", onClick: () => newTab() }}
          />
        )}
      </div>
      <BrowserSearch />
      <ExtensionPopup />
      <AddExtensionDialog />
      <PermissionDialog view={view} />
    </div>
  );
}
