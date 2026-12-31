import { useState } from "react";
import { KeyRound, MonitorSmartphone } from "lucide-react";
import { BrowserAddress, FramedBar, IconButton } from "@misty-ui/desktop";
import { BrowserNavigationButtons } from "@/features/browser/webviews/BrowserNavigationButtons";
import { editAddress } from "./browserActions";
import { useBrowserDialogs } from "./BrowserDialogs";
import { BrowserMenu, type BrowserDialog } from "./BrowserMenu";
import { BrowserPageControls } from "./BrowserPageControls";
import { BrowserPasskeysDialog } from "./BrowserPasskeyCard";
import { RemoteBrowserTabsDialog } from "./RemoteBrowserTabSurface";
import type { WebTab } from "./browserTabs";
import { SignInsButton } from "./SignInsButton";
import { SiteInfo } from "./SiteInfo";
import { hostAddress } from "./webAddress";
import { goBack, goForward, hardReload, reloadPage, stopPage, useLivePage } from "./webPages";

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
  const [passkeysOpen, setPasskeysOpen] = useState(false);
  const [remoteTabsOpen, setRemoteTabsOpen] = useState(false);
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
        <IconButton label="Passkeys" onClick={() => setPasskeysOpen(true)}>
          <KeyRound />
        </IconButton>
        <IconButton label="Tabs on other computers" onClick={() => setRemoteTabsOpen(true)}>
          <MonitorSmartphone />
        </IconButton>
        <BrowserPageControls tab={tab} />
        <SignInsButton />
      </FramedBar>
      {dialogs}
      <BrowserPasskeysDialog
        open={passkeysOpen}
        tabUrl={tab?.url}
        onClose={() => setPasskeysOpen(false)}
      />
      <RemoteBrowserTabsDialog open={remoteTabsOpen} onClose={() => setRemoteTabsOpen(false)} />
    </>
  );
}
