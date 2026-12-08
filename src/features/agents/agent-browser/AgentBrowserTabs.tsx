import { Globe } from "lucide-react";
import { useEffect, useState } from "react";
import { Spinner, Text, type TabStripTab } from "@misty/ui";
import { addPersonTab } from "@/features/agents/tabs/agent_person_tabs";
import { closeAgentTab } from "@/features/agents/tabs/agent_tabs";
import {
  isBrowserOpen,
  showViewTab,
  useAgentBrowser,
  type AgentBrowserTab,
  type AgentBrowserView,
} from "./agent_browser_store";
import { SiteIcon } from "@/features/browser";

const PAGE = "browser:";

export const agentTabLabel = (tab: AgentBrowserTab | undefined) => {
  if (!tab) return "Page";
  if (tab.title) return tab.title;
  if (!tab.url) return "New tab";
  try {
    return new URL(tab.url).hostname.replace(/^www\./, "");
  } catch {
    return "Page";
  }
};

function AgentTabIcon({ tab }: { tab: AgentBrowserTab | undefined }) {
  const page = tab?.url && /^https?:\/\//i.test(tab.url) ? tab.url : null;
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [page, tab?.faviconUrl]);
  if (tab?.loading)
    return (
      <Text bare className="flex shrink-0">
        <Spinner label={false} />
      </Text>
    );
  if (page && !failed)
    return (
      <SiteIcon
        className="size-full select-none object-contain"
        url={page}
        icon={tab?.faviconUrl}
        onFailed={() => setFailed(true)}
      />
    );
  return <Globe aria-hidden="true" />;
}

export const browserPageScope = (id: string) =>
  id.startsWith(PAGE) ? id.slice(PAGE.length) : undefined;

export function newBrowserPage(conversationId: string, view: AgentBrowserView) {
  const scope = addPersonTab(conversationId, {
    id: view.id,
    label: view.label,
    taskId: view.taskId,
  });
  if (scope) showViewTab(conversationId, view.id, scope);
}

export function useBrowserPages(conversationId: string) {
  const chat = useAgentBrowser((state) => state.chats[conversationId]);
  const pages = useAgentBrowser((state) => state.tabs);
  const view = isBrowserOpen(chat)
    ? (chat!.views.find((item) => item.id === chat!.shownView) ?? chat!.views[0])
    : undefined;
  if (!view || !view.tabs.length) return undefined;
  const tabs: TabStripTab[] = view.tabs.map((scope) => {
    const label = agentTabLabel(pages[scope]);
    return {
      id: PAGE + scope,
      label,
      icon: <AgentTabIcon tab={pages[scope]} />,
      closeLabel: `Close ${label}`,
    };
  });
  return {
    view,
    tabs,
    shown: PAGE + view.shownScope,
    show: (scope: string) => showViewTab(conversationId, view.id, scope),
    close: (scope: string) => closeAgentTab(scope),
  };
}
