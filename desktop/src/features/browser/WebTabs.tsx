import { HatGlasses, SquarePen, SquarePlus, Trash2, Ungroup, X } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useShallow } from "zustand/react/shallow";
import {
  MenuItem,
  MenuSeparator,
  RenameItemDialog,
  Spinner,
  type TabStripGroup,
  type TabStripTab,
} from "@misty-ui/desktop";
import { newTab } from "./place/browserActions";
import {
  closeGroup,
  groupTab,
  moveGroup,
  moveTab,
  showTab,
  tabName,
  ungroup,
  updateGroup,
  updateTab,
  useBrowserTabs,
  webTab,
  type WebTab,
} from "./place/browserTabs";
import { GroupEditor } from "./place/GroupEditor";
import { SiteMark } from "./place/SiteMark";
import { TabMenu } from "./place/TabMenu";
import { closeTab, useLivePages } from "./place/webPages";

export const isWebTab = (id: string) => Boolean(webTab(id));

/**
 * Drops a tab where it now stands among the strip's `order`. False when its place among the web
 * tabs is the same as before, so what moved is the browser among the other panes.
 */
export function moveWebTab(id: string, order: readonly string[], group?: string | null): boolean {
  const { tabs } = useBrowserTabs.getState();
  const tab = webTab(id);
  if (!tab) return false;
  const web = order.filter(isWebTab);
  const from = tabs.indexOf(tab);
  const at = web.indexOf(id);
  // From the keyboard it takes the group of the tab it steps over.
  const passed = webTab(web[at > from ? at - 1 : at + 1] ?? null);
  const next = group === undefined ? (at === from ? tab : passed)?.group : (group ?? undefined);
  if (at === from && next === tab.group) return false;
  moveTab(id, { before: web[at + 1] ?? null, group: next });
  return true;
}

export function TabIcon({ tab, loading }: { tab: WebTab; loading?: boolean }) {
  if (loading) return <Spinner size="sm" label={false} />;
  return tab.private ? <HatGlasses aria-hidden /> : <SiteMark url={tab.url} icon={tab.icon} />;
}

export interface WebTabs {
  tabs: TabStripTab[];
  groups: TabStripGroup[];
  active: string | null;
  show(id: string): void;
  close(id: string): void;
  toggleGroup(id: string): void;
  moveGroup(id: string, before: string | null): void;
  /** Joins a tab to the group of the one it was dropped on, or starts one with it. */
  join(id: string, target: string): void;
  joinGroup(id: string, group: string): void;
  dialogs: ReactNode;
}

/** The person's open web pages, as tabs and groups of the toolkit's own strip. */
export function useWebTabs(onHide: () => void): WebTabs {
  const tabs = useBrowserTabs((state) => state.tabs);
  const groups = useBrowserTabs((state) => state.groups);
  const active = useBrowserTabs((state) => state.active);
  const loadingById = useLivePages(
    useShallow((state) => {
      const next: Record<string, boolean> = {};
      for (const tab of tabs) {
        if (state[tab.id]?.loading) next[tab.id] = true;
      }
      return next;
    }),
  );
  const [editing, setEditing] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const renamed = tabs.find((tab) => tab.id === renaming);
  return {
    active,
    tabs: tabs.map((tab) => {
      const label = tabName(tab);
      return {
        id: tab.id,
        label,
        full: tab.private ? `${label}, private` : label,
        icon: <TabIcon tab={tab} loading={Boolean(loadingById[tab.id])} />,
        closeLabel: `Close ${label}`,
        group: tab.group,
        menu: <TabMenu tab={tab} onRename={setRenaming} onEditGroup={setEditing} onHide={onHide} />,
      };
    }),
    groups: groups.map((group) => ({
      id: group.id,
      label: group.title,
      color: group.color,
      collapsed: group.collapsed,
      menu: (
        <>
          <MenuItem icon={SquarePen} label="Edit group" onSelect={() => setEditing(group.id)} />
          <MenuItem icon={SquarePlus} label="New tab in group" onSelect={() => newTab(group.id)} />
          <MenuSeparator />
          <MenuItem icon={Ungroup} label="Ungroup" onSelect={() => ungroup(group.id)} />
          <MenuItem icon={X} label="Close group" onSelect={() => closeGroup(group.id, true)} />
          <MenuItem
            icon={Trash2}
            label="Delete group"
            onSelect={() => closeGroup(group.id, false)}
          />
        </>
      ),
    })),
    show: showTab,
    close: closeTab,
    toggleGroup: (id) =>
      updateGroup(id, { collapsed: !groups.find((group) => group.id === id)?.collapsed }),
    moveGroup,
    join: (id, target) => {
      if (!isWebTab(id) || !isWebTab(target)) return;
      const group = webTab(target)?.group;
      const joined = group ?? groupTab(target, "new");
      if (!joined) return;
      groupTab(id, joined);
      if (!group) setEditing(joined);
    },
    joinGroup: (id, group) => {
      if (isWebTab(id)) groupTab(id, group);
    },
    dialogs: (
      <>
        {editing ? (
          <GroupEditor key={editing} id={editing} onClose={() => setEditing(null)} />
        ) : null}
        {renamed ? (
          <RenameItemDialog
            key={renamed.id}
            title="Rename tab"
            initialName={tabName(renamed)}
            onConfirm={async (name) => updateTab(renamed.id, { name })}
            onClose={() => setRenaming(null)}
          />
        ) : null}
      </>
    ),
  };
}
