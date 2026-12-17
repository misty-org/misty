// Orca 298e0587 reopenClosedBrowserPage. Local person tabs only. Never
// recreate an agent's page, its handle, a grant or a temporary profile.
import { useLayoutEffect, useRef } from "react";
import { useSettingsStore } from "@/features/settings";
import { booleanSetting } from "@/features/settings/settings_values";
import { agentTab, closeAgentTab } from "@/features/agents/tabs/agent_tabs";
import { addPersonTab } from "@/features/agents/tabs/agent_person_tabs";
import { privateScope } from "@/features/agents/tabs/private_profile";
import {
  isBrowserOpen,
  showViewTab,
  useAgentBrowser,
  viewOfTab,
  type AgentBrowserView,
} from "./agent_browser_store";
import {
  currentGeneration,
  recordClosedPage,
  takeClosedPage,
  useClosedPage,
} from "./closed_browser_pages";
import { recentPage } from "./use_browser_recents";

function retaining() {
  const document = useSettingsStore.getState().settings?.document;
  return booleanSetting(document ?? {}, "general", "browser_session_history", true);
}

function personal(view: AgentBrowserView | undefined, id: string) {
  if (
    !view?.id.startsWith("person-") ||
    view.taskId ||
    view.status !== "done" ||
    !id.startsWith("person-")
  )
    return false;
  const host = agentTab(id);
  const tab = useAgentBrowser.getState().tabs[id];
  return !!(
    host?.byPerson &&
    !host.busy &&
    !host.runId &&
    !host.taskId &&
    !host.privateProfile &&
    tab &&
    !tab.privateProfile &&
    host.viewId === tab.viewId &&
    host.url === tab.url
  );
}

function restorable(url: string) {
  const page = recentPage(url);
  if (!page) return;
  const target = new URL(page.url);
  const fragments = new URLSearchParams(target.hash.slice(1).split("?").pop());
  const accountKey = /auth|session|assertion|credential|ticket|jwt|otp|passcode|^key$/i;
  if ([...target.searchParams.keys(), ...fragments.keys()].some((key) => accountKey.test(key)))
    return;
  return page;
}

// Called only for interactive tab-strip and browser shortcut closes.
// Programmatic disposal, sleep and pressure eviction are never recorded.
export async function closeBrowserPage(id: string, owner?: string) {
  const found = viewOfTab(id);
  const tab = useAgentBrowser.getState().tabs[id];
  const page =
    found && tab && !tab.loading && !tab.pinned && personal(found.view, id) && retaining()
      ? restorable(tab.url)
      : undefined;
  const session = page && found ? privateScope(found.chat.conversationId) : undefined;
  const generation = currentGeneration();
  await closeAgentTab(id);
  if (
    page &&
    session &&
    owner === session &&
    found &&
    !useAgentBrowser.getState().tabs[id] &&
    privateScope(found.chat.conversationId) === session &&
    retaining()
  ) {
    recordClosedPage(session, { id, url: page.url }, generation);
  }
}

export function useReopenBrowserTab(
  conversation: string | undefined,
  view: AgentBrowserView | undefined,
  session: string,
  enabled: boolean,
) {
  const page = useClosedPage(session);
  const active = useRef<string | undefined>(undefined);
  useLayoutEffect(() => {
    active.current = enabled ? session : undefined;
    return () => {
      active.current = undefined;
    };
  }, [session, enabled]);
  if (!page || !conversation || !view || !enabled || !personal(view, view.shownScope)) return;
  return () => {
    const chat = useAgentBrowser.getState().chats[conversation];
    const selected = chat?.views.find((item) => item.id === chat.shownView);
    if (
      active.current !== session ||
      document.hidden ||
      !isBrowserOpen(chat) ||
      !selected ||
      selected.id !== view.id ||
      selected.shownScope !== view.shownScope ||
      !selected.tabs.includes(selected.shownScope) ||
      !personal(selected, selected.shownScope) ||
      privateScope(conversation) !== session ||
      !retaining()
    )
      return false;
    const item = takeClosedPage(session, page);
    if (!item) return false;
    const scope = addPersonTab(conversation, selected, item.url);
    showViewTab(conversation, selected.id, scope);
    return true;
  };
}
