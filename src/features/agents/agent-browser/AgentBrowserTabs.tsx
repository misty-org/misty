import { Globe, Pin } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import { BrowserTabActions, Spinner, Text, notify, type TabStripTab } from "@misty/ui";
import { addPersonTab } from "@/features/agents/tabs/agent_person_tabs";
import { closeBrowserPage } from "./reopen_browser_tab";
import { agentTab } from "@/features/agents/tabs/agent_tabs";
import {
  isBrowserOpen,
  pinBrowserTab,
  showViewTab,
  useAgentBrowser,
  type AgentBrowserTab,
  type AgentBrowserView,
  type PrivateTabProfile,
} from "./agent_browser_store";
import { SiteIcon, pageMediaKey, usePageMedia, setPageMuted } from "@/features/browser";
import { detectShortcutPlatform } from "@/features/shortcuts";
import { confirmAction } from "@/shared/lib/confirm_action";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { useProfileWindowStore, useSpaceWindowStore } from "@/features/app-windows";
import { recentPage } from "./use_browser_recents";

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
  if (page && !failed && !tab?.privateProfile)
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

export function newBrowserPage(
  conversationId: string,
  view: AgentBrowserView,
  url?: string,
  profile?: PrivateTabProfile,
) {
  const scope = addPersonTab(
    conversationId,
    {
      id: view.id,
      label: view.label,
      taskId: view.taskId,
    },
    url,
    ...(profile ? ([profile] as const) : []),
  );
  if (scope) showViewTab(conversationId, view.id, scope);
}

interface PanelActions {
  reveal(): void;
  onEmpty(): void;
}

// Keep a right-click menu or pending confirmation from acting after the
// person switches profiles, Spaces, conversations or browser views.
function useBrowserOwner(conversation: string, view?: AgentBrowserView) {
  const account = useAgentAccountId();
  const { profile, windowId } = useProfileWindowStore();
  const space = useSpaceWindowStore((state) => state.identity.spaceId);
  const key = JSON.stringify([
    account,
    profile.id,
    windowId,
    space,
    conversation,
    view?.id,
    view?.taskId,
  ]);
  const session = JSON.stringify([account, profile.id, windowId, space, conversation]);
  const owner = useMemo(() => ({ key, session, mounted: false }), [key, session]);
  useLayoutEffect(() => {
    owner.mounted = true;
    return () => {
      owner.mounted = false;
    };
  }, [owner]);
  return owner;
}

export function useBrowserPages(conversationId: string, panel?: PanelActions) {
  const chat = useAgentBrowser((state) => state.chats[conversationId]);
  const pages = useAgentBrowser((state) => state.tabs);
  const view = isBrowserOpen(chat)
    ? (chat!.views.find((item) => item.id === chat!.shownView) ?? chat!.views[0])
    : undefined;
  const owner = useBrowserOwner(conversationId, view);
  const media = usePageMedia((state) => state.pages);
  const muted = usePageMedia((state) => state.muted);
  if (!view || !view.tabs.length) return undefined;

  function current(scope: string) {
    if (!owner.mounted || !view) return;
    const state = useAgentBrowser.getState();
    const chat = state.chats[conversationId];
    if (!chat || !isBrowserOpen(chat) || chat.shownView !== view.id) return;
    const active = chat.views.find((item) => item.id === view.id);
    const tab = state.tabs[scope];
    if (
      !active?.tabs.includes(scope) ||
      active.taskId !== view.taskId ||
      tab?.scopeId !== scope ||
      (tab.privateProfile && tab.privateProfile.scope !== owner.session)
    )
      return;
    return { view: active, tab };
  }
  const close = (scope: string) => {
    const item = current(scope);
    if (!item) return;
    if (item.view.status === "working" || agentTab(scope)?.busy) {
      notify({ message: "Wait for the agent to finish using this page before closing it." });
      return;
    }
    if (item.view.tabs.length < 2) panel?.onEmpty();
    return closeBrowserPage(scope, owner.session);
  };
  const closable = (scope: string) => {
    const item = current(scope);
    const host = agentTab(scope);
    return item?.view.status === "done" && host?.byPerson && !host.busy && !item.tab.pinned;
  };
  const closeOthers = async (keep: string) => {
    const selected = current(keep);
    if (selected?.view.status !== "done") return;
    const candidates = selected.view.tabs
      .filter((scope) => scope !== keep && closable(scope))
      .map((scope) => ({ scope, host: agentTab(scope), url: pages[scope]?.url }));
    if (
      !candidates.length ||
      !(await confirmAction(
        "Close the other unpinned pages you opened in this browser view? Unsaved forms may be lost. Agent pages stay open.",
        "Close other tabs?",
      ))
    )
      return;
    for (const { scope, host, url } of candidates) {
      if (current(keep)?.view.status !== "done") return;
      if (!closable(scope) || agentTab(scope) !== host || current(scope)?.tab.url !== url) continue;
      if (current(scope)?.view.shownScope === scope) showViewTab(conversationId, view.id, keep);
      await closeBrowserPage(scope, owner.session);
    }
  };

  const canMute = detectShortcutPlatform() === "macos";
  const closableTabs = new Set(
    view.tabs.filter((scope) => {
      const host = agentTab(scope);
      return !pages[scope]?.pinned && host?.byPerson && !host.busy;
    }),
  );
  const tabs: TabStripTab[] = view.tabs
    .filter((scope) => (pages[scope]?.privateProfile?.scope ?? owner.session) === owner.session)
    .map((scope) => {
      const tab = pages[scope];
      const label =
        (tab?.privateProfile ? "[" + tab.privateProfile.name + "] " : "") + agentTabLabel(tab);
      const pinned = tab?.pinned === true;
      const page = { kind: "browser" as const, id: tab?.viewId ?? "" };
      const pageKey = pageMediaKey(page);
      const sound =
        page.id && canMute && (media[pageKey]?.media.playing || muted[pageKey])
          ? {
              muted: Boolean(muted[pageKey]),
              onToggle: () => {
                if (current(scope)?.tab.viewId === page.id && agentTab(scope)?.viewId === page.id)
                  setPageMuted(page, !usePageMedia.getState().muted[pageKey]);
              },
            }
          : undefined;
      const address = recentPage(tab?.url)?.url;
      const withAddress = (action: (url: string, active: AgentBrowserView) => void) => {
        if (!address) return;
        return () => {
          const item = current(scope);
          if (
            item &&
            item.tab.privateProfile?.id === tab?.privateProfile?.id &&
            recentPage(item.tab.url)?.url === address
          )
            action(address, item.view);
        };
      };
      return {
        id: PAGE + scope,
        label,
        full: pinned ? label + " (pinned)" : label,
        icon: pinned ? <Pin aria-hidden /> : <AgentTabIcon tab={tab} />,
        sound,
        closeLabel: pinned ? undefined : "Close " + label,
        menu: (
          <BrowserTabActions
            pinned={pinned}
            sound={sound}
            onTogglePin={() => {
              if (current(scope)) pinBrowserTab(conversationId, view.id, scope, !pinned);
            }}
            onDuplicate={
              view.status !== "done"
                ? undefined
                : withAddress((url, active) => {
                    if (active.status !== "done" || agentTab(scope)?.busy) return;
                    newBrowserPage(conversationId, active, url, tab?.privateProfile);
                    panel?.reveal();
                  })
            }
            onCopy={withAddress(async (url) => {
              try {
                await navigator.clipboard.writeText(url);
              } catch {
                notify({ message: "Couldn’t copy the address.", tone: "error" });
              }
            })}
            onOpenExternally={withAddress((url) => {
              void openSystemExternalLink(url).catch(() =>
                notify({ message: "Couldn’t open the default browser.", tone: "error" }),
              );
            })}
            onClose={
              view.status === "working" || agentTab(scope)?.busy
                ? undefined
                : () => void close(scope)
            }
            onCloseOthers={
              view.status === "done" && closableTabs.size > Number(closableTabs.has(scope))
                ? () => void closeOthers(scope)
                : undefined
            }
          />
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
