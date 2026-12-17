// Orca's active-tab-rename-target.ts and terminal-tab-rename-request.ts
// address the exact tab instance. Rename the local shell label only.
import { useLayoutEffect, useState } from "react";
import { RenameItemDialog } from "@misty/ui";
import {
  activeLayoutView,
  layoutTabs,
  tabLabel,
  useProfileWindowStore,
  useWorkspaceStore,
  type WorkspaceLayout,
  type WorkspaceTab,
} from "@/features/app-windows";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";

type Target = {
  owner: string;
  tabId: string;
  viewId: string;
  route: string;
  title?: string;
  initial: string;
  activeOnly: boolean;
};
function resolveTab(layout: WorkspaceLayout, id: string | undefined) {
  const tab = layoutTabs(layout).find((tab) => tab.id === id);
  if (!tab) return;
  const view = activeLayoutView(tab);
  if (!view || view.placeholder) return;
  return { tab, view };
}
function matches(target: Target, layout: WorkspaceLayout, owner: string) {
  if (target.owner !== owner || (target.activeOnly && layout.activeTabId !== target.tabId))
    return false;
  const next = resolveTab(layout, target.tabId);
  return (
    next?.view.id === target.viewId &&
    next.view.route === target.route &&
    next.tab.title === target.title
  );
}

export function useWorkspaceTabRename(layout: WorkspaceLayout, account: string, spaceId?: string) {
  const [target, setTarget] = useState<Target>();
  const profile = useProfileWindowStore((s) => s.profile.id);
  const windowId = useProfileWindowStore((s) => s.windowId);
  const owner = JSON.stringify([account, profile, windowId, spaceId]);
  const shortcut = useShortcutLabel("workspace.rename_tab");
  const live = target && matches(target, layout, owner);
  useLayoutEffect(() => {
    if (target && !live) setTarget(undefined);
  }, [target, live]);
  function open(selected?: WorkspaceTab) {
    const current = useWorkspaceStore.getState().layout;
    const exact = resolveTab(current, selected?.id ?? current.activeTabId);
    if (!exact || target) return false;
    const { tab, view } = exact;
    if (selected && activeLayoutView(selected)?.id !== view.id) return false;
    setTarget({
      owner,
      tabId: tab.id,
      viewId: view.id,
      route: view.route,
      title: tab.title,
      initial: tabLabel(tab),
      activeOnly: !selected,
    });
  }
  useShortcutHandler(
    "workspace.rename_tab",
    () => open(),
    !target && !!resolveTab(layout, layout.activeTabId),
  );
  const dialog =
    target && live ? (
      <RenameItemDialog
        key={target.tabId}
        title="Rename tab"
        initialName={target.initial}
        optional
        onConfirm={async (name) => {
          const state = useWorkspaceStore.getState();
          if (!matches(target, state.layout, owner))
            throw Error("This tab changed. Reopen it before renaming.");
          if (name.length > 160 || /[\p{Cc}\p{Cf}]/u.test(name))
            throw Error("Use up to 160 visible characters.");
          state.renameTab(target.tabId, name);
        }}
        onClose={() => setTarget(undefined)}
      />
    ) : null;
  return { open, dialog, shortcut };
}
