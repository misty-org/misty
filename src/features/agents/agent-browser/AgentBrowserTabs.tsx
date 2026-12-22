import { Copy, ExternalLink, Globe, X } from "lucide-react";
import { useEffect, useState } from "react";
import { MenuItem, notify, Spinner, Text, type TabStripTab } from "@misty/ui";
import { SiteIcon } from "@/features/browser";
import { agentTab, closeAgentTab } from "@/features/agents/tabs/agent_tabs";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import {
  isBrowserOpen,
  showViewTab,
  useAgentBrowser,
  type AgentBrowserTab,
} from "./agent_browser_store";

const PAGE = "browser:";

export const agentTabLabel = (tab: AgentBrowserTab | undefined) => {
  if (!tab) return "Page";
  if (tab.title) return tab.title;
  if (!tab.url || tab.url === "about:blank") return "New tab";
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

/** The pages this chat's agents have open, as tabs of the side panel. */
export function useBrowserPages(conversationId: string, onEmpty?: () => void) {
  const chat = useAgentBrowser((state) => state.chats[conversationId]);
  const pages = useAgentBrowser((state) => state.tabs);
  const view = isBrowserOpen(chat)
    ? (chat!.views.find((item) => item.id === chat!.shownView) ?? chat!.views[0])
    : undefined;
  if (!view || !view.tabs.length) return undefined;

  const busy = (scope: string) => view.status === "working" || Boolean(agentTab(scope)?.busy);
  const close = (scope: string) => {
    if (busy(scope)) {
      notify({ message: "Wait for the agent to finish using this page before closing it." });
      return;
    }
    if (view.tabs.length < 2) onEmpty?.();
    return closeAgentTab(scope);
  };
  const tabs: TabStripTab[] = view.tabs.map((scope) => {
    const tab = pages[scope];
    const label = agentTabLabel(tab);
    const url = tab?.url ?? "";
    return {
      id: PAGE + scope,
      label,
      full: label,
      icon: <AgentTabIcon tab={tab} />,
      closeLabel: "Close " + label,
      menu: (
        <>
          <MenuItem
            icon={Copy}
            label="Copy page address"
            disabled={!url}
            onSelect={() =>
              void navigator.clipboard
                .writeText(url)
                .catch(() => notify({ message: "Couldn’t copy the address.", tone: "error" }))
            }
          />
          <MenuItem
            icon={ExternalLink}
            label="Open in default browser"
            disabled={!url}
            onSelect={() =>
              void openSystemExternalLink(url).catch(() =>
                notify({ message: "Couldn’t open the default browser.", tone: "error" }),
              )
            }
          />
          <MenuItem
            icon={X}
            label="Close tab"
            disabled={busy(scope)}
            onSelect={() => void close(scope)}
          />
        </>
      ),
    };
  });
  return {
    view,
    tabs,
    shown: PAGE + view.shownScope,
    show: (scope: string) => showViewTab(conversationId, view.id, scope),
    close,
  };
}
