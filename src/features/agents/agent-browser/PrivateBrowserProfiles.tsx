// Orca's BrowserToolbarMenu profile switch with owner, scope and action
// revalidation. Session partition handles always come from native WebKit.
import { useLayoutEffect, useRef } from "react";
import { BrowserProfilesDialog } from "@misty/ui";
import { agentTab, switchPrivateProfile } from "@/features/agents/tabs/agent_tabs";
import {
  privateInUse,
  privateProfiles,
  privateScope,
} from "@/features/agents/tabs/private_profile";
import {
  isBrowserOpen,
  useAgentBrowser,
  type AgentBrowserView,
  type AgentBrowserTab,
} from "./agent_browser_store";
import { newBrowserPage } from "./AgentBrowserTabs";

export function canSelectProfile(
  view: AgentBrowserView | undefined,
  page: AgentBrowserTab | undefined,
) {
  if (
    !page ||
    !view?.id.startsWith("person-") ||
    view.taskId ||
    view.status !== "done" ||
    !page.scopeId.startsWith("person-") ||
    view.shownScope !== page.scopeId ||
    page.loading
  )
    return false;
  const host = agentTab(page.scopeId);
  return (
    !!host?.byPerson &&
    !host.busy &&
    !host.taskId &&
    !host.runId &&
    host.viewId === page.viewId &&
    host.privateProfile?.id === page.privateProfile?.id
  );
}

export function PrivateBrowserProfiles({
  scope,
  conversation,
  view,
  page,
  onClose,
}: {
  scope: string;
  conversation: string;
  view: AgentBrowserView;
  page: AgentBrowserTab;
  onClose(): void;
}) {
  const active = useRef(false);
  const first = useRef({ scope, page, view, host: agentTab(page.scopeId) });
  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  function current() {
    const initial = first.current;
    const { chats, tabs } = useAgentBrowser.getState();
    const chat = chats[conversation];
    const shown = chat?.views.find((v) => v.id === chat.shownView);
    const tab = tabs[initial.page.scopeId];
    return !!(
      active.current &&
      !document.hidden &&
      initial.scope === scope &&
      privateScope(conversation) === scope &&
      chat &&
      isBrowserOpen(chat) &&
      shown?.id === initial.view.id &&
      shown.tabs.includes(initial.page.scopeId) &&
      tab &&
      tab.viewId === initial.page.viewId &&
      tab.url === initial.page.url &&
      tab.privateProfile?.id === initial.page.privateProfile?.id &&
      (!tab.privateProfile || tab.privateProfile.scope === scope) &&
      agentTab(tab.scopeId) === initial.host &&
      canSelectProfile(shown, tab)
    );
  }
  return (
    <BrowserProfilesDialog
      current={page.privateProfile?.id}
      hasPage={!!page.url}
      inUse={(id) => privateInUse(scope, id)}
      onProfiles={(action) => privateProfiles(scope, action, current)}
      onClose={onClose}
      onSelect={async (profile, newTab) => {
        const rows = await privateProfiles(scope, { kind: "list" }, current);
        if (
          !current() ||
          (profile && !rows.some((row) => row.id === profile.id && row.name === profile.name))
        )
          throw Error("Profile changed");
        const next = profile ? { ...profile, scope } : undefined;
        if (newTab) newBrowserPage(conversation, view, "", next);
        else await switchPrivateProfile(page.scopeId, next, current);
      }}
    />
  );
}
