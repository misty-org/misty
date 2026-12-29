import { useState } from "react";
import {
  recordProfileCookieImport,
  useBrowserProfiles,
} from "@/features/browser/settings/browser_profiles";
import { CookieImportDialog } from "@/features/browser/settings/CookieImportDialog";
import type { BrowserDialog } from "./BrowserMenu";
import { NewBrowserProfileDialog, SwitchProfileDialog } from "./BrowserProfileDialogs";
import { browserStore, tabStore, useBrowserTabs, type WebTab } from "./browser_tabs";
import { ClearDataDialog } from "./ClearDataDialog";
import { DownloadsDialog } from "./DownloadsDialog";
import { ExtensionsDialog } from "./ExtensionsDialog";
import { BookmarksDialog, HistoryDialog } from "./SavedPagesDialog";
import { TabSearchDialog } from "./TabSearchDialog";
import { reloadPage, switchTabProfile, useLivePage } from "./web_pages";

/** What the browser menu opens, and moving the open tab to another profile. */
export function useBrowserDialogs(
  tab: WebTab | undefined,
  dialog: BrowserDialog | null,
  onDialog: (dialog: BrowserDialog | null) => void,
) {
  const person = useBrowserTabs((state) => state.person);
  const profiles = useBrowserProfiles(person || undefined);
  const page = useLivePage(tab?.id ?? null);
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
  const dialogs = (
    <>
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
  return { switchProfile: requestSwitchProfile, dialogs };
}
