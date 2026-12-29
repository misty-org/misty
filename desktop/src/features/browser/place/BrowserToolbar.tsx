import { BrowserAddress, FramedBar } from "@misty/ui";
import { BrowserNavigationButtons } from "@/features/browser/webviews/BrowserNavigationButtons";
import { editAddress } from "./browser_actions";
import { useBrowserDialogs } from "./BrowserDialogs";
import { BrowserMenu, type BrowserDialog } from "./BrowserMenu";
import type { WebTab } from "./browser_tabs";
import { SignInsButton } from "./SignInsButton";
import { SiteInfo } from "./SiteInfo";
import { hostAddress } from "./web_address";
import { goBack, goForward, hardReload, reloadPage, stopPage, useLivePage } from "./web_pages";

/** Over the page: back, forward and reload, its address, and the browser menu with its dialogs. */
export function BrowserToolbar({
  tab,
  dialog,
  onDialog,
}: {
  tab?: WebTab;
  dialog: BrowserDialog | null;
  onDialog(dialog: BrowserDialog | null): void;
}) {
  const page = useLivePage(tab?.id ?? null);
  const id = tab?.id ?? "";
  const { switchProfile, dialogs } = useBrowserDialogs(tab, dialog, onDialog);
  return (
    <>
      <FramedBar
        size="tools"
        start={
          <>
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
            <BrowserAddress site={tab ? hostAddress(tab.url) : ""} onOpen={editAddress}>
              <SiteInfo tab={tab} />
              <BrowserMenu tab={tab} onOpen={onDialog} onSwitchProfile={switchProfile} />
            </BrowserAddress>
          </>
        }
      >
        <SignInsButton />
      </FramedBar>
      {dialogs}
    </>
  );
}
