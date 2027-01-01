import { useEffect, useMemo } from "react";
import { X } from "lucide-react";
import { MenuItem, notify } from "@misty-ui/desktop";
import { useWorkspaceViewShown } from "@app/windows";
import { leaveAgentPages, showAgentPages, useAgentPages } from "@features/browser";
import { BrowserPage, BrowserSidebar } from "@features/browser/place";
import { useAgentAccountId } from "@features/agents/personal/agentAccount";
import { isPageWorkspace } from "@features/agents/page-agents/pageWorkspace";
import { useSessionRegistry } from "@features/agents/sessions";
import { agentTab, closeAgentTab } from "@features/agents/tabs/agentTabs";
import { AgentBrowser } from "./AgentBrowser";
import { AgentTabIcon, agentTabLabel } from "./AgentBrowserTabs";
import { useAgentBrowserPip } from "./agentBrowserPipStore";
import { showView, showViewTab, useAgentBrowser, type AgentBrowserView } from "./agentBrowserStore";

/** The site alone. The rest of an address can hold a sign-in's secrets. */
const siteOf = (url: string) => {
  try {
    return new URL(url).hostname;
  } catch {
    return "";
  }
};

interface AgentPageRow {
  scope: string;
  chat: string;
  view: AgentBrowserView;
}

/** Every page open for the chats that have no toolkit: Buddy's, and those beside Browser and Files. */
function useAgentPageRows(): AgentPageRow[] {
  const account = useAgentAccountId();
  const sessions = useSessionRegistry((state) => state.sessionsById);
  const chats = useAgentBrowser((state) => state.chats);
  return useMemo(
    () =>
      Object.values(chats)
        .filter((chat) => isPageWorkspace(sessions[chat.conversationId]?.workspaceId, account))
        .flatMap((chat) =>
          chat.views.flatMap((view) =>
            view.tabs.map((scope) => ({ scope, chat: chat.conversationId, view })),
          ),
        ),
    [account, chats, sessions],
  );
}

function useShownRow(rows: AgentPageRow[]): AgentPageRow | undefined {
  const shown = useAgentPages((state) => state.chat);
  const chat = useAgentBrowser((state) => (shown ? state.chats[shown] : undefined));
  const view = chat?.views.find((item) => item.id === chat.shownView) ?? chat?.views[0];
  return rows.find((row) => row.chat === shown && row.scope === view?.shownScope);
}

const isBusy = ({ scope, view }: AgentPageRow) =>
  view.status === "working" || Boolean(agentTab(scope)?.busy);

function close(row: AgentPageRow) {
  if (isBusy(row)) {
    notify({ message: "Wait for the agent to finish using this page before closing it." });
    return;
  }
  void closeAgentTab(row.scope);
}

/** The Browser page, where the pages agents open show as well as the person's own. */
export function BrowserPageWithAgents() {
  const row = useShownRow(useAgentPageRows());
  const tab = useAgentBrowser((state) => (row ? state.tabs[row.scope] : undefined));
  const chosen = useAgentPages((state) => state.chat);
  const onScreen = useWorkspaceViewShown();
  useEffect(() => {
    useAgentPages.setState({ onScreen });
    return () => useAgentPages.setState({ onScreen: false });
  }, [onScreen]);
  // The chat's last page is gone, so the person's own tab shows again.
  useEffect(() => {
    if (chosen && !row) leaveAgentPages();
  }, [chosen, row]);
  const scope = row?.scope;
  const view = tab?.viewId ?? "";
  const title = agentTabLabel(tab);
  const site = siteOf(tab?.url ?? "");
  useEffect(() => {
    useAgentPages.setState({ open: scope ? { tabId: scope, view, title, site } : null });
  }, [scope, view, title, site]);
  // It shows in full here, so it doesn't float over itself.
  useEffect(() => {
    const pip = useAgentBrowserPip.getState();
    if (onScreen && scope && pip.target?.scope === scope) pip.close();
  }, [onScreen, scope]);
  return (
    <BrowserPage
      agent={
        row
          ? { page: <AgentBrowser conversationId={row.chat} />, close: () => close(row) }
          : undefined
      }
    />
  );
}

/** The Browser page's sidebar, with the pages agents have open after the person's own tabs. */
export function BrowserSidebarWithAgents() {
  const rows = useAgentPageRows();
  const shown = useShownRow(rows);
  const pages = useAgentBrowser((state) => state.tabs);
  const rowOf = (scope: string) => rows.find((row) => row.scope === scope);
  return (
    <BrowserSidebar
      agents={{
        active: shown?.scope ?? null,
        tabs: rows.map((row) => ({
          id: row.scope,
          label: agentTabLabel(pages[row.scope]),
          icon: <AgentTabIcon tab={pages[row.scope]} />,
          menu: (
            <MenuItem
              icon={X}
              label="Close tab"
              disabled={isBusy(row)}
              onSelect={() => close(row)}
            />
          ),
        })),
        onSelect: (scope) => {
          const row = rowOf(scope);
          if (!row) return;
          showView(row.chat, row.view.id);
          showViewTab(row.chat, row.view.id, scope);
          showAgentPages(row.chat);
        },
        onClose: (scope) => {
          const row = rowOf(scope);
          if (row) close(row);
        },
      }}
    />
  );
}
