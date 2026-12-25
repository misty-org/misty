import { useState } from "react";
import { BrowserAddress, FramedBar } from "@misty/ui";
import {
  recordProfileCookieImport,
  useBrowserProfiles,
} from "@/features/browser/settings/browser_profiles";
import { CookieImportDialog } from "@/features/browser/settings/CookieImportDialog";
import { BrowserNavigationButtons } from "@/features/browser/webviews/BrowserNavigationButtons";
import { editAddress } from "./browser_actions";
import { BrowserMenu, type BrowserDialog } from "./BrowserMenu";
import { NewBrowserProfileDialog, SwitchProfileDialog } from "./BrowserProfileDialogs";
import { browserStore, tabStore, useBrowserTabs, type WebTab } from "./browser_tabs";
import { ClearDataDialog } from "./ClearDataDialog";
import { DownloadsDialog } from "./DownloadsDialog";
import { ExtensionsDialog } from "./ExtensionsDialog";
import { BookmarksDialog, HistoryDialog } from "./SavedPagesDialog";
import { SignInsButton } from "./SignInsButton";
import { SiteInfo } from "./SiteInfo";
import { TabSearchDialog } from "./TabSearchDialog";
import { hostAddress } from "./web_address";
import {
  goBack,
  goForward,
  hardReload,
  reloadPage,
  stopPage,
  switchTabProfile,
  useLivePage,
} from "./web_pages";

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
  const person = useBrowserTabs((state) => state.person);
  const profiles = useBrowserProfiles(person || undefined);
  const page = useLivePage(tab?.id ?? null);
  const id = tab?.id ?? "";
  const [pendingProfile, setPendingProfile] = useState<{
    tabId: string;
    profileId: string | null;
    name: string;
  } | null>(null);
  const activeProfile =
    tab && !tab.private && tab.profileId
      ? profiles.find((profile) => profile.id === tab.profileId)
      : undefined;
  const importStore = activeProfile?.dataStoreIdentifier ?? browserStore();
  const requestSwitchProfile = (profileId: string | null, fallbackName?: string) => {
    if (!tab || tab.private) return;
    if ((profileId || undefined) === tab.profileId) return;
    const name = profileId
      ? (profiles.find((profile) => profile.id === profileId)?.name ?? fallbackName ?? "profile")
      : "Default";
    if (page.view) setPendingProfile({ tabId: tab.id, profileId, name });
    else switchTabProfile(tab.id, profileId);
  };
  const close = () => onDialog(null);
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
              <BrowserMenu tab={tab} onOpen={onDialog} onSwitchProfile={requestSwitchProfile} />
            </BrowserAddress>
          </>
        }
      >
        <SignInsButton />
      </FramedBar>
      {dialog === "extensions" ? <ExtensionsDialog onClose={close} /> : null}
      {dialog === "history" ? <HistoryDialog onClose={close} /> : null}
      {dialog === "downloads" ? <DownloadsDialog onClose={close} /> : null}
      {dialog === "tabs" ? <TabSearchDialog onClose={close} /> : null}
      {dialog === "clear" ? <ClearDataDialog onClose={close} /> : null}
      {dialog === "bookmarks" ? <BookmarksDialog onClose={close} /> : null}
      {dialog === "import-cookies" && importStore ? (
        <CookieImportDialog
          key={importStore}
          name={activeProfile?.name ?? "your Browser"}
          store={importStore}
          last={activeProfile?.lastCookieImport}
          onClose={close}
          onImported={(result) => {
            if (activeProfile && person) {
              recordProfileCookieImport(person, activeProfile.id, {
                sourceId: result.sourceId,
                browser: result.browser,
                imported: result.imported,
                importedAt: Date.now(),
                domains: result.domains,
              });
            }
            if (tab && !tab.private && page.view && tabStore(tab) === importStore) {
              reloadPage(tab.id);
            }
          }}
        />
      ) : null}
      {dialog === "new-profile" && person ? (
        <NewBrowserProfileDialog
          scope={person}
          onCreated={(profileId, name) => requestSwitchProfile(profileId, name)}
          onClose={close}
        />
      ) : null}
      {pendingProfile ? (
        <SwitchProfileDialog
          profileName={pendingProfile.name}
          onConfirm={() => switchTabProfile(pendingProfile.tabId, pendingProfile.profileId)}
          onClose={() => setPendingProfile(null)}
        />
      ) : null}
    </>
  );
}
