import { BrowserNavigationButtons } from "@/features/browser/webviews/BrowserNavigationButtons";
import { BrowserPageControls } from "./BrowserPageControls";
import { useBrowserTabs } from "./browser_tabs";
import { goBack, goForward, hardReload, reloadPage, stopPage, useLivePage } from "./web_pages";

/** Back, forward, reload and page controls for the open web page, in the window's title bar. */
export function BrowserTravel() {
  const active = useBrowserTabs((state) => state.active);
  const tab = useBrowserTabs((state) => state.tabs.find((item) => item.id === state.active));
  const page = useLivePage(active);
  const id = active ?? "";
  return (
    <div className="flex items-center gap-0.5">
      <BrowserNavigationButtons
        pageId={page.view}
        canGoBack={page.canGoBack}
        canGoForward={page.canGoForward}
        showStop={page.loading}
        reloadDisabled={!page.view}
        onTravel={(direction) => (direction < 0 ? goBack(id) : goForward(id))}
        onStop={() => stopPage(id)}
        onReload={() => reloadPage(id)}
        onHardReload={() => hardReload(id)}
      />
      <BrowserPageControls tab={tab} />
    </div>
  );
}
