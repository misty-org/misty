import { HatGlasses, Pencil, StarOff } from "lucide-react";
import { useState } from "react";
import {
  BrowserSidebarAddress,
  BrowserSidebarFavorites,
  BrowserSidebarFrame,
  BrowserSidebarTabs,
  IconButton,
  MenuItem,
  RenameItemDialog,
} from "@misty/ui";
import { pageLabel } from "@/features/browser/webviews/page_label";
import {
  recordProfileCookieImport,
  useBrowserProfiles,
} from "@/features/browser/settings/browser_profiles";
import { CookieImportDialog } from "@/features/browser/settings/CookieImportDialog";
import { useBrowserExtensionActions } from "@/shared/lib/plugin_browser_actions";
import { editAddress, newTab, openFavorite, removeFavorite } from "./browser_actions";
import { BrowserMenu, type BrowserDialog } from "./BrowserMenu";
import { NewBrowserProfileDialog, SwitchProfileDialog } from "./BrowserProfileDialogs";
import {
  browserStore,
  changeLibrary,
  moveTab,
  showTab,
  tabStore,
  updateGroup,
  updateTab,
  useBrowserLibrary,
  useBrowserTabs,
  type SavedSite,
  type WebTab,
} from "./browser_tabs";
import { ClearDataDialog } from "./ClearDataDialog";
import { DownloadsDialog } from "./DownloadsDialog";
import { ExtensionIcon } from "./ExtensionIcon";
import { extensionAction, openExtension, useExtensions, useExtensionsLoaded } from "./extensions";
import { ExtensionsDialog } from "./ExtensionsDialog";
import { GroupEditor } from "./GroupEditor";
import { PluginActions } from "./PluginActions";
import { BookmarksDialog, HistoryDialog } from "./SavedPagesDialog";
import { SiteInfo } from "./SiteInfo";
import { SiteMark } from "./SiteMark";
import { TabSearchDialog } from "./TabSearchDialog";
import { TabMenu } from "./TabMenu";
import { hostAddress } from "./web_address";
import { closeTab, reloadPage, switchTabProfile, useLivePages } from "./web_pages";

const tabName = (tab: WebTab) => tab.name || pageLabel(tab.url, tab.title);

/** A tab keeps its favorite's id after it moves on, so the site has to match too. */
const onFavorite = (tab: WebTab | undefined, site: SavedSite) =>
  tab?.favorite === site.id && new URL(tab.url).origin === new URL(site.url).origin;

/** The Browser's sidebar: the address, favorites, and every open page down its side. */
export function BrowserSidebar() {
  const tabs = useBrowserTabs((state) => state.tabs);
  const groups = useBrowserTabs((state) => state.groups);
  const active = useBrowserTabs((state) => state.active);
  const person = useBrowserTabs((state) => state.person);
  const profiles = useBrowserProfiles(person || undefined);
  const pages = useLivePages();
  const { favorites } = useBrowserLibrary();
  const [dialog, setDialog] = useState<BrowserDialog | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<{ kind: "tab" | "favorite"; id: string } | null>(null);
  const [pendingProfile, setPendingProfile] = useState<{
    tabId: string;
    profileId: string | null;
    name: string;
  } | null>(null);
  const extensions = useExtensions((state) => state.items);
  const pluginActions = useBrowserExtensionActions();
  useExtensionsLoaded();
  const pinnedExtensions = extensions.filter((item) =>
    item.pinned && ["Open", "Options"].includes(extensionAction(item)),
  );
  const tab = tabs.find((item) => item.id === active);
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
    if (pages[tab.id]?.view) setPendingProfile({ tabId: tab.id, profileId, name });
    else switchTabProfile(tab.id, profileId);
  };
  const renamed =
    renaming?.kind === "tab"
      ? tabs.find((item) => item.id === renaming.id)
      : favorites.find((site) => site.id === renaming?.id);

  return (
    <BrowserSidebarFrame
      data-browser-shortcuts="sidebar"
      foot={
        pinnedExtensions.length > 0 || pluginActions.length > 0 ? (
          <>
            {pinnedExtensions.map((item) => (
              <IconButton
                key={item.id}
                size="sm"
                label={item.name}
                onClick={(event) =>
                  openExtension(item, event.currentTarget, extensionAction(item) === "Options")
                }
              >
                <ExtensionIcon extension={item} />
              </IconButton>
            ))}
            <PluginActions />
          </>
        ) : undefined
      }
    >
      <BrowserSidebarAddress site={tab ? hostAddress(tab.url) : ""} onOpen={editAddress}>
        <SiteInfo tab={tab} />
        <BrowserMenu tab={tab} onOpen={setDialog} onSwitchProfile={requestSwitchProfile} />
      </BrowserSidebarAddress>
      <BrowserSidebarFavorites
        favorites={favorites.map((site) => ({
          id: site.id,
          label: pageLabel(site.url, site.title),
          icon: <SiteMark url={site.url} icon={site.icon} />,
          current: onFavorite(tab, site),
          menu: (
            <>
              <MenuItem
                icon={Pencil}
                label="Rename"
                onSelect={() => setRenaming({ kind: "favorite", id: site.id })}
              />
              <MenuItem
                icon={StarOff}
                label="Remove from favorites"
                onSelect={() => removeFavorite(site.id)}
              />
            </>
          ),
        }))}
        onOpen={(id) => {
          const site = favorites.find((item) => item.id === id);
          if (site) openFavorite(site);
        }}
        onMove={(ids) =>
          changeLibrary((library) => ({
            ...library,
            favorites: ids.flatMap((id) => library.favorites.find((site) => site.id === id) ?? []),
          }))
        }
      />
      <BrowserSidebarTabs
        active={active}
        tabs={tabs.map((item) => ({
          id: item.id,
          label: tabName(item),
          icon: item.private ? (
            <HatGlasses aria-label="Private" />
          ) : (
            <SiteMark url={item.url} icon={item.icon} />
          ),
          group: item.group,
          loading: pages[item.id]?.loading,
          menu: (
            <TabMenu
              tab={item}
              onRename={(id) => setRenaming({ kind: "tab", id })}
              onEditGroup={setEditing}
            />
          ),
        }))}
        groups={groups.map((group) => ({
          id: group.id,
          label: group.title,
          color: group.color,
          collapsed: group.collapsed,
        }))}
        onSelect={showTab}
        onClose={closeTab}
        onMove={moveTab}
        onNew={() => newTab()}
        onToggleGroup={(id) =>
          updateGroup(id, { collapsed: !groups.find((group) => group.id === id)?.collapsed })
        }
        onEditGroup={setEditing}
      />
      {editing ? <GroupEditor key={editing} id={editing} onClose={() => setEditing(null)} /> : null}
      {dialog === "extensions" ? <ExtensionsDialog onClose={() => setDialog(null)} /> : null}
      {dialog === "history" ? <HistoryDialog onClose={() => setDialog(null)} /> : null}
      {dialog === "downloads" ? <DownloadsDialog onClose={() => setDialog(null)} /> : null}
      {dialog === "tabs" ? <TabSearchDialog onClose={() => setDialog(null)} /> : null}
      {dialog === "clear" ? <ClearDataDialog onClose={() => setDialog(null)} /> : null}
      {dialog === "bookmarks" ? <BookmarksDialog onClose={() => setDialog(null)} /> : null}
      {dialog === "import-cookies" && importStore ? (
        <CookieImportDialog
          key={importStore}
          name={activeProfile?.name ?? "your Browser"}
          store={importStore}
          last={activeProfile?.lastCookieImport}
          onClose={() => setDialog(null)}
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
            if (tab && !tab.private && pages[tab.id]?.view && tabStore(tab) === importStore) {
              reloadPage(tab.id);
            }
          }}
        />
      ) : null}
      {dialog === "new-profile" && person ? (
        <NewBrowserProfileDialog
          scope={person}
          onCreated={(profileId, name) => requestSwitchProfile(profileId, name)}
          onClose={() => setDialog(null)}
        />
      ) : null}
      {pendingProfile ? (
        <SwitchProfileDialog
          profileName={pendingProfile.name}
          onConfirm={() => switchTabProfile(pendingProfile.tabId, pendingProfile.profileId)}
          onClose={() => setPendingProfile(null)}
        />
      ) : null}
      {renaming && renamed ? (
        <RenameItemDialog
          key={renaming.id}
          title={renaming.kind === "tab" ? "Rename tab" : "Rename favorite"}
          initialName={
            renaming.kind === "tab"
              ? tabName(renamed as WebTab)
              : pageLabel(renamed.url, renamed.title)
          }
          onConfirm={async (name) => {
            if (renaming.kind === "tab") updateTab(renaming.id, { name });
            else
              changeLibrary((library) => ({
                ...library,
                favorites: library.favorites.map((site) =>
                  site.id === renaming.id ? { ...site, title: name } : site,
                ),
              }));
          }}
          onClose={() => setRenaming(null)}
        />
      ) : null}
    </BrowserSidebarFrame>
  );
}
