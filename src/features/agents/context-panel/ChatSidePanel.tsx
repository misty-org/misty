import { Maximize2, Minimize2, Wrench, Plus } from "lucide-react";
import { useContext, useState } from "react";
import { useShortcutLabel } from "@/features/shortcuts";
import { registerPanelMenu } from "./use_panel_shortcuts";
import {
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  IconButton,
  MenuItem,
  MenuTrigger,
  TabStrip,
  ToolLines,
  ToolSuspense,
  Toolkit,
  lazyTool,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { useWorkspaceViewId } from "@/features/app-windows";
import {
  agentTabLabel,
  browserPageScope,
  useBrowserPages,
} from "@/features/agents/agent-browser/AgentBrowserTabs";
import { useAgentBrowser } from "@/features/agents/agent-browser/agent_browser_store";
import { closeAgentTab } from "@/features/agents/tabs/agent_tabs";
import { browserPaneKey } from "./panes/BrowserPane";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import {
  terminalChatKey,
  terminalTabTitle,
  useTerminalStore,
  type TerminalTab,
} from "./terminal/terminal_store";
import { terminalAPI, type KeptTerminal } from "./terminal/terminal_api";
import { useTerminalLive } from "./terminal/terminal_live";
import { KeptTerminals, terminalWorkers } from "./terminal/KeptTerminals";
import { useChangeTotals, useChatChanges } from "./chat_activity_api";
import { chatToolInfo, paneOrder } from "./chat_tools";
import { useToolShortcuts } from "./ChatTools";
import {
  sidePanelTabs,
  sidePanelWidened,
  useSidePanel,
  type ChatPane,
  type PaneTab,
} from "./side_panel_store";
import { WorkspaceToolsContext } from "./workspace_tools";
import { isToolkitExtraPane, useToolkitExtraHost } from "./toolkit_extra_panes";
import { SideChatAccess } from "@/features/agents/conversations/view/side_chat_drafts";

const ChangesPane = lazyTool(() => import("./panes/ChangesPane"));
const BrowserPane = lazyTool(() => import("./panes/BrowserPane"));
const FilesPane = lazyTool(() => import("./panes/FilesPane"));
const TerminalPane = lazyTool(() => import("./panes/TerminalPane"));
const SideChatPane = lazyTool(() => import("./panes/SideChatPane"));
const TasksPane = lazyTool(() => import("./panes/TasksPane"));

const TERMINAL_TAB = "terminal:";
const noTerminalTabs: TerminalTab[] = [];
const terminalTabId = (id: string) =>
  id.startsWith(TERMINAL_TAB) ? id.slice(TERMINAL_TAB.length) : undefined;

const TOOL_TAB = "tool:";
const toolTab = (id: string) => {
  if (!id.startsWith(TOOL_TAB)) return;
  const [pane, ...rest] = id.slice(TOOL_TAB.length).split(":");
  return { pane: pane as ChatPane, id: rest.join(":") };
};

function usePaneAvailable() {
  const extraHost = useToolkitExtraHost((state) => state.host);
  const tools = useContext(WorkspaceToolsContext);
  const sideChatAccess = useContext(SideChatAccess);
  return (pane: ChatPane) => {
    if (tools[pane]) return true;
    if (pane === "simulator" || pane === "automations") return false;
    if (pane === "sideChat" && !sideChatAccess) return false;
    if (!isToolkitExtraPane(pane)) return true;
    return !!extraHost && (pane !== "plugins" || extraHost.hasPluginPanels);
  };
}

/** The open tabs this chat can draw. One only a workspace has waits until it is back in one. */
function useShownTabs() {
  const available = usePaneAvailable();
  const rawTabs = useSidePanel((state) => state.tabs);
  const rawPanes = useSidePanel((state) => state.panes);
  const rawActive = useSidePanel((state) => state.active);
  const rawActiveTabId = useSidePanel((state) => state.activeTabId);
  const resolved = sidePanelTabs({
    tabs: rawTabs,
    panes: rawPanes,
    active: rawActive,
    activeTabId: rawActiveTabId,
  });
  const tabs = resolved.tabs.filter((tab) => available(tab.pane));
  const activeTab =
    (resolved.activeTabId ? tabs.find((tab) => tab.id === resolved.activeTabId) : undefined) ??
    tabs[0] ??
    null;
  return { tabs, activeTab, active: activeTab?.pane ?? null, activeId: activeTab?.id ?? null };
}

function PaneMenu({
  conversationId,
  terminalChat,
  closeActive,
}: {
  conversationId: string;
  terminalChat: string;
  closeActive(): boolean;
}) {
  const shortcuts = useToolShortcuts();
  const tools = useContext(WorkspaceToolsContext);
  const changes = useChatChanges(conversationId);
  const totals = useChangeTotals(changes.data);
  const [kept, setKept] = useState<KeptTerminal[]>([]);
  const [open, setOpen] = useState(false);
  const shortcut = useShortcutLabel("rightPanel.new");
  const toggle = (next: boolean) => {
    setOpen(next);
    if (next)
      void terminalAPI
        .list()
        .then(setKept)
        .catch(() => setKept([]));
  };
  const availablePanes = paneOrder.filter(usePaneAvailable());
  return (
    <DropdownMenu open={open} onOpenChange={toggle}>
      <MenuTrigger
        iconOnly
        icon={Plus}
        label="Open a pane"
        shortcut={shortcut || undefined}
        data-chat-pane-menu=""
        ref={(trigger) => {
          if (trigger) return registerPanelMenu(trigger, { open: () => toggle(true), closeActive });
        }}
      />
      <DropdownMenuContent align="start">
        {availablePanes.map((pane) => (
          <MenuItem
            key={pane}
            icon={chatToolInfo[pane].icon}
            label={chatToolInfo[pane].name}
            shortcut={shortcuts[pane] || undefined}
            count={
              pane === "changes" && !tools.changes && totals.files ? (
                <ToolLines added={totals.added} removed={totals.removed} />
              ) : undefined
            }
            onSelect={() => {
              const panel = useSidePanel.getState();
              if (tools[pane]?.again) {
                if (panel.panes.includes(pane)) tools[pane].again();
                panel.open(pane);
                return;
              }
              if (pane === "terminal" && !tools.terminal) {
                const store = useTerminalStore.getState();
                const existing = store.tabsByChat[terminalChat] ?? noTerminalTabs;
                if (existing.length > 0 && panel.panes.includes("terminal")) {
                  store.newTab(terminalChat, existing[existing.length - 1].folder);
                }
                panel.open("terminal");
                return;
              }
              panel.spawn(pane);
            }}
          />
        ))}
        {tools.terminal ? null : <KeptTerminals terminalChat={terminalChat} kept={kept} />}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function OpenPane(props: {
  pane: ChatPane;
  tabId: string;
  conversationId: string;
  agent: AgentProfile;
}) {
  const extraHost = useToolkitExtraHost((state) => state.host);
  const tool = useContext(WorkspaceToolsContext)[props.pane];
  const what = chatToolInfo[props.pane].name.toLowerCase();
  const body = (() => {
    if (tool) return tool.render(props.tabId);
    switch (props.pane) {
      case "changes":
        return (
          <ChangesPane
            key={`${props.conversationId}:${props.tabId}`}
            conversationId={props.conversationId}
          />
        );
      case "browser":
        return <BrowserPane conversationId={props.conversationId} tabId={props.tabId} />;
      case "files":
        return (
          <FilesPane
            key={props.tabId}
            conversationId={props.conversationId}
            agent={props.agent}
            tabId={props.tabId}
          />
        );
      case "terminal":
        return <TerminalPane conversationId={props.conversationId} />;
      case "sideChat":
        return (
          <SideChatPane
            key={props.tabId}
            conversationId={props.conversationId}
            agent={props.agent}
          />
        );
      case "tasks":
        return <TasksPane key={props.tabId} conversationId={props.conversationId} />;
      case "simulator":
      case "automations":
        return null;
      case "plugins":
        return extraHost
          ? extraHost.render(props.pane, () => useSidePanel.getState().closeTab(props.tabId))
          : null;
    }
  })();
  return (
    <ToolSuspense label={`Loading ${what}`} what={what}>
      {body}
    </ToolSuspense>
  );
}

function closeExtraBrowserTabs(conversationId: string, tabId: string) {
  const scope = browserPaneKey(conversationId, tabId);
  const chat = useAgentBrowser.getState().chats[scope];
  if (!chat) return;
  for (const view of chat.views) {
    for (const scopeId of view.tabs) void closeAgentTab(scopeId);
  }
}

export function ChatSidePanelHeader(props: { conversationId: string }) {
  const { tabs: shownTabs, active, activeId } = useShownTabs();
  const tools = useContext(WorkspaceToolsContext);
  const widened = useSidePanel(sidePanelWidened);
  const panel = useSidePanel.getState();
  const pages = useBrowserPages(chatKey(props.conversationId), () => panel.closeTab("browser"));
  const browserChats = useAgentBrowser((state) => state.chats);
  const browserTabMap = useAgentBrowser((state) => state.tabs);
  const terminalChat = terminalChatKey(props.conversationId, useWorkspaceViewId());
  const terminalTabs = useTerminalStore(
    (state) => state.tabsByChat[terminalChat] ?? noTerminalTabs,
  );
  const activeTerminalId = useTerminalStore((state) => state.activeByChat[terminalChat]);
  const terminalLive = useTerminalLive((state) => state.byId);
  const shownTerminalId =
    terminalTabs.find((tab) => tab.id === activeTerminalId)?.id ??
    terminalTabs[terminalTabs.length - 1]?.id;

  const paneCounts = new Map<ChatPane, number>();
  const tabs = shownTabs.flatMap((entry: PaneTab) => {
    const pane = entry.pane;
    const occurrence = (paneCounts.get(pane) ?? 0) + 1;
    paneCounts.set(pane, occurrence);
    const own = tools[pane]?.tabs;
    if (own?.items.length && occurrence === 1) {
      const Icon = chatToolInfo[pane].icon;
      return own.items.map((item) => ({
        id: `${TOOL_TAB}${pane}:${item.id}`,
        label: item.label,
        icon: <Icon aria-hidden="true" />,
        closeLabel: `Close ${item.label}`,
      }));
    }
    if (pane === "browser" && entry.id === "browser" && pages) return pages.tabs;
    if (pane === "browser" && entry.id !== "browser") {
      const scope = browserPaneKey(props.conversationId, entry.id);
      const bChat = browserChats[scope];
      const bView = bChat?.views.find((v) => v.id === bChat.shownView) ?? bChat?.views[0];
      const bTab = bView ? browserTabMap[bView.shownScope] : undefined;
      const Icon = chatToolInfo.browser.icon;
      const label = bTab?.title || bTab?.url ? agentTabLabel(bTab) : `Browser ${occurrence}`;
      return [
        {
          id: entry.id,
          label,
          full: label,
          icon: <Icon aria-hidden="true" />,
          closeLabel: `Close ${label}`,
        },
      ];
    }
    if (pane === "terminal" && !tools.terminal && terminalTabs.length && occurrence === 1) {
      const Icon = chatToolInfo.terminal.icon;
      return terminalTabs.map((tab, index) => {
        const live = terminalLive[tab.id];
        const label = terminalTabTitle(tab, index, live?.title);
        return {
          id: TERMINAL_TAB + tab.id,
          label,
          icon: <Icon aria-hidden="true" />,
          closeLabel: `Close ${label.toLowerCase()}`,
          working: terminalWorkers(live),
        };
      });
    }
    const Icon = chatToolInfo[pane].icon;
    const baseName = chatToolInfo[pane].name;
    const label = occurrence > 1 ? `${baseName} ${occurrence}` : baseName;
    return [
      {
        id: entry.id,
        label,
        icon: <Icon aria-hidden="true" />,
        closeLabel: `Close ${label.toLowerCase()}`,
      },
    ];
  });
  const ownTabs = active ? tools[active]?.tabs : undefined;
  const activeTabId = ownTabs?.active
    ? `${TOOL_TAB}${active}:${ownTabs.active}`
    : activeId === "browser" && pages
      ? pages.shown
      : active === "terminal" && !tools.terminal && shownTerminalId
        ? TERMINAL_TAB + shownTerminalId
        : activeId;
  const closeTab = (id: string) => {
    const own = toolTab(id);
    if (own) {
      tools[own.pane]?.tabs?.close(own.id);
      return;
    }
    const scope = browserPageScope(id);
    if (scope) {
      void pages?.close(scope);
      return;
    }
    const termId = terminalTabId(id);
    if (termId) {
      if (terminalTabs.length < 2) panel.close("terminal");
      useTerminalStore.getState().closeTab(terminalChat, termId);
      return;
    }
    const closing = useSidePanel.getState().tabs.find((tab) => tab.id === id);
    if (closing?.pane === "browser" && closing.id !== "browser") {
      closeExtraBrowserTabs(props.conversationId, closing.id);
    }
    panel.closeTab(id);
  };
  const closeActive = () => {
    const current = sidePanelTabs(useSidePanel.getState());
    if (
      !activeTabId ||
      !active ||
      !activeId ||
      !current.tabs.some((tab) => tab.id === activeId) ||
      !tabs.some((tab) => tab.id === activeTabId && tab.closeLabel)
    )
      return false;
    // Closing terminal tabs destroys live sessions. Keep that action explicit.
    if (active === "terminal" || (activeId === "browser" && !pages)) return false;
    closeTab(activeTabId);
    return true;
  };
  const maximize = useShortcutLabel("rightPanel.toggleMaximized");
  const hide = useShortcutLabel("rightPanel.toggle");
  return (
    <FramedBar
      start={
        <TabStrip
          inline
          label="Panes"
          tabs={tabs}
          active={activeTabId}
          onSelect={(id) => {
            const own = toolTab(id);
            if (own) {
              tools[own.pane]?.tabs?.select(own.id);
              panel.select(own.pane);
              return;
            }
            const scope = browserPageScope(id);
            if (scope) {
              pages?.show(scope);
              panel.selectTab("browser");
              return;
            }
            const termId = terminalTabId(id);
            if (termId) {
              useTerminalStore.getState().selectTab(terminalChat, termId);
              panel.select("terminal");
              return;
            }
            panel.selectTab(id);
          }}
          onClose={closeTab}
          onReorder={(id, index) => {
            const ownerTabId = (tabId: string): string | undefined => {
              const own = toolTab(tabId);
              if (own) return shownTabs.find((tab) => tab.pane === own.pane)?.id;
              if (browserPageScope(tabId)) return "browser";
              if (terminalTabId(tabId)) return shownTabs.find((tab) => tab.pane === "terminal")?.id;
              return shownTabs.some((tab) => tab.id === tabId) ? tabId : undefined;
            };
            const movedId = ownerTabId(id);
            if (!movedId) return;
            const currentIds = tabs.map((tab) => tab.id);
            const fromIndex = currentIds.indexOf(id);
            if (fromIndex < 0) return;
            const nextIds = [...currentIds];
            nextIds.splice(fromIndex, 1);
            nextIds.splice(Math.max(0, Math.min(nextIds.length, index)), 0, id);
            const nextTabOrder: string[] = [];
            for (const tabId of nextIds) {
              const owner = ownerTabId(tabId);
              if (owner && !nextTabOrder.includes(owner)) nextTabOrder.push(owner);
            }
            const targetIndex = nextTabOrder.indexOf(movedId);
            if (targetIndex < 0) return;
            const allTabs = useSidePanel.getState().tabs;
            const anchorId = nextTabOrder[targetIndex + 1];
            const globalTarget = anchorId
              ? allTabs.filter((tab) => tab.id !== movedId).findIndex((tab) => tab.id === anchorId)
              : allTabs.length - 1;
            if (globalTarget >= 0) panel.reorderTab(movedId, globalTarget);
          }}
          after={
            <PaneMenu
              conversationId={props.conversationId}
              terminalChat={terminalChat}
              closeActive={closeActive}
            />
          }
        />
      }
    >
      {tabs.length ? (
        <IconButton
          label={widened ? "Restore width" : "Widen"}
          aria-pressed={widened}
          shortcut={maximize || undefined}
          onClick={() => panel.toggleWidened()}
        >
          {widened ? <Minimize2 /> : <Maximize2 />}
        </IconButton>
      ) : null}
      <IconButton
        label="Toolkit"
        aria-pressed={true}
        shortcut={hide || undefined}
        onClick={() => panel.togglePanel()}
      >
        <Wrench />
      </IconButton>
    </FramedBar>
  );
}

export function ChatSidePanel(props: { conversationId: string; agent: AgentProfile }) {
  const { tabs: shownTabs, activeId } = useShownTabs();
  const tools = useContext(WorkspaceToolsContext);
  const panel = useSidePanel.getState();
  const shortcuts = useToolShortcuts();
  const changes = useChatChanges(props.conversationId);
  const totals = useChangeTotals(changes.data);
  const availablePanes = paneOrder.filter(usePaneAvailable());
  return (
    <section
      data-workspace-side-panel=""
      aria-label="Side panel"
      className="relative flex min-h-0 min-w-0 flex-1 flex-col"
    >
      {shownTabs.length ? (
        shownTabs.map((tab) => (
          <div key={tab.id} className={tab.id === activeId ? "contents" : "hidden"}>
            <OpenPane
              pane={tab.pane}
              tabId={tab.id}
              conversationId={props.conversationId}
              agent={props.agent}
            />
          </div>
        ))
      ) : (
        <Toolkit
          tools={availablePanes.map((pane) => ({
            id: pane,
            label: chatToolInfo[pane].name,
            icon: chatToolInfo[pane].icon,
            shortcut: shortcuts[pane] || undefined,
            badge:
              pane === "changes" && !tools.changes && totals.files ? (
                <ToolLines added={totals.added} removed={totals.removed} />
              ) : undefined,
            onSelect: () => panel.spawn(pane),
          }))}
        />
      )}
    </section>
  );
}
