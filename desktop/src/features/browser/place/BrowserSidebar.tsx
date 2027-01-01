import { useState } from "react";
import { useShallow } from "zustand/react/shallow";
import {
  BrowserSidebarAddress,
  BrowserSidebarFavorites,
  BrowserSidebarFrame,
  BrowserSidebarTabs,
  RenameItemDialog,
  type BrowserSidebarTab,
} from "@misty-ui/desktop";
import { SidebarMigrationCard } from "@features/account/migrations";
import { TabIcon } from "@features/browser/WebTabs";
import { editAddress, newTab } from "./browserActions";
import { useBrowserDialogs } from "./BrowserDialogs";
import { BrowserMenu, type BrowserDialog } from "./BrowserMenu";
import { moveTab, showTab, tabName, updateGroup, updateTab, useBrowserTabs } from "./browserTabs";
import { useFavorites, usePinnedExtensions } from "./FavoritesBar";
import { GroupEditor } from "./GroupEditor";
import { SignInsButton } from "./SignInsButton";
import { SiteInfo } from "./SiteInfo";
import { TabMenu } from "./TabMenu";
import { hostAddress } from "./webAddress";
import { closeTab, useLivePages } from "./webPages";

/** The pages agents have open, listed after the person's own tabs. */
export interface AgentPagesListed {
  tabs: readonly BrowserSidebarTab[];
  /** The one on screen in place of the person's tab. */
  active: string | null;
  onSelect(id: string): void;
  onClose(id: string): void;
}

/** The Browser page's sidebar: the address, favorites, and every open page down its side. */
export function BrowserSidebar({ agents }: { agents?: AgentPagesListed }) {
  const tabs = useBrowserTabs((state) => state.tabs);
  const groups = useBrowserTabs((state) => state.groups);
  const active = useBrowserTabs((state) => state.active);
  const loadingById = useLivePages(
    useShallow((state) => {
      const next: Record<string, boolean> = {};
      for (const item of tabs) {
        if (state[item.id]?.loading) next[item.id] = true;
      }
      return next;
    }),
  );
  const tab = agents?.active ? undefined : tabs.find((item) => item.id === active);
  const isAgents = (id: string) => Boolean(agents?.tabs.some((item) => item.id === id));
  const [dialog, setDialog] = useState<BrowserDialog | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const renamed = tabs.find((item) => item.id === renaming);
  const { switchProfile, dialogs } = useBrowserDialogs(tab, dialog, setDialog);
  const { dialog: favoriteDialog, ...favorites } = useFavorites(tab);
  const pinned = usePinnedExtensions();
  return (
    <BrowserSidebarFrame
      data-browser-shortcuts="sidebar"
      foot={
        <div className="grid gap-1">
          {pinned}
          <SidebarMigrationCard surface="browser" />
        </div>
      }
    >
      <BrowserSidebarAddress site={tab ? hostAddress(tab.url) : ""} onOpen={editAddress}>
        <SiteInfo tab={tab} />
        <SignInsButton />
        <BrowserMenu tab={tab} onOpen={setDialog} onSwitchProfile={switchProfile} />
      </BrowserSidebarAddress>
      <BrowserSidebarFavorites {...favorites} />
      <BrowserSidebarTabs
        active={agents?.active ?? active}
        tabs={[
          ...tabs.map((item) => ({
            id: item.id,
            label: tabName(item),
            icon: <TabIcon tab={item} />,
            group: item.group,
            loading: Boolean(loadingById[item.id]),
            menu: <TabMenu tab={item} onRename={setRenaming} onEditGroup={setEditing} />,
          })),
          ...(agents?.tabs ?? []),
        ]}
        groups={groups.map((group) => ({
          id: group.id,
          label: group.title,
          color: group.color,
          collapsed: group.collapsed,
        }))}
        onSelect={(id) => (isAgents(id) ? agents?.onSelect(id) : showTab(id))}
        onClose={(id) => (isAgents(id) ? agents?.onClose(id) : closeTab(id))}
        onMove={(id, place) => {
          if (isAgents(id)) return;
          const before = place.before && isAgents(place.before) ? null : place.before;
          moveTab(id, { ...place, before });
        }}
        onNew={() => newTab()}
        onToggleGroup={(id) =>
          updateGroup(id, { collapsed: !groups.find((group) => group.id === id)?.collapsed })
        }
        onEditGroup={setEditing}
      />
      {editing ? <GroupEditor key={editing} id={editing} onClose={() => setEditing(null)} /> : null}
      {dialogs}
      {favoriteDialog}
      {renamed ? (
        <RenameItemDialog
          key={renamed.id}
          title="Rename tab"
          initialName={tabName(renamed)}
          onConfirm={async (name) => updateTab(renamed.id, { name })}
          onClose={() => setRenaming(null)}
        />
      ) : null}
    </BrowserSidebarFrame>
  );
}
