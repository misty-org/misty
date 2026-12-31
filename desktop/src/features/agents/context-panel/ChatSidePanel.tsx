import { browserAvailable } from "@/shared/platform/os";
import { Maximize2, Minimize2, Plus } from "lucide-react";
import { useContext, useState } from "react";
import { useShortcutLabel } from "@/features/shortcuts";
import { registerPanelMenu } from "./usePanelShortcuts";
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
} from "@misty-ui/desktop";
import type { AgentProfile } from "@/shared/schemas";
import { useWorkspaceViewId } from "@/features/app-windows";
import {
  browserPageScope,
  useBrowserPages,
} from "@/features/agents/agent-browser/AgentBrowserTabs";
import { setBrowserExpanded } from "@/features/agents/agent-browser/agentBrowserStore";
import { newTab } from "@/features/browser";
import { isWebTab, moveWebTab, useWebTabs } from "@/features/browser/WebTabs";
import { chatKey } from "@/features/agents/conversations/state/draftChat";
import {
  terminalChatKey,
  terminalTabTitle,
  useTerminalStore,
  type TerminalTab,
} from "./terminal/terminalStore";
import { terminalAPI, type KeptTerminal } from "./terminal/terminalApi";
import { useTerminalLive } from "./terminal/terminalLive";
import { KeptTerminals, terminalWorkers } from "./terminal/KeptTerminals";
import { useChangeTotals, useChatChanges } from "./chatActivityApi";
import { chatToolInfo, paneOrder } from "./chatToolsHelpers";
import { CoveringPanelClose } from "./CoveringPanelClose";
import { useToolShortcuts } from "./ChatTools";
import {
  sidePanelTabs,
  sidePanelWidened,
  useSidePanel,
  type ChatPane,
  type PaneTab,
} from "./sidePanelStore";
import { WorkspaceToolsContext } from "./workspaceTools";

const ChangesPane = lazyTool(() => import("./panes/ChangesPane"));
const BuildPullRequestsPane = lazyTool(() => import("./panes/BuildPullRequestsPane"));
const BrowserPane = lazyTool(() => import("./panes/BrowserPane"));
const FilesPane = lazyTool(() => import("./panes/FilesPane"));
const TerminalPane = lazyTool(() => import("./panes/TerminalPane"));
const PortsPane = lazyTool(() => import("./panes/PortsPane"));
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
  const tools = useContext(WorkspaceToolsContext);
  return (pane: ChatPane) => {
    if (pane === "browser" && !browserAvailable()) return false;
    if (tools[pane]) return true;
    return pane !== "simulator" && pane !== "machine" && pane !== "swarm";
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
              if (pane === "browser" && !tools.browser && panel.panes.includes("browser")) {
                setBrowserExpanded(chatKey(conversationId), false);
                panel.open("browser");
                newTab();
                return;
              }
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
      case "prs":
        return (
          <BuildPullRequestsPane
            key={`${props.conversationId}:${props.tabId}`}
            conversationId={props.conversationId}
          />
        );
      case "browser":
        return <BrowserPane conversationId={props.conversationId} />;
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
      case "ports":
        return <PortsPane conversationId={props.conversationId} />;
      case "tasks":
        return <TasksPane key={props.tabId} conversationId={props.conversationId} />;
      case "simulator":
      case "machine":
      case "swarm":
        return null;
    }
  })();
  return (
    <ToolSuspense label={`Loading ${what}`} what={what}>
      {body}
    </ToolSuspense>
  );
}

export function ChatSidePanelHeader(props: { conversationId: string }) {
  const { tabs: shownTabs, active, activeId } = useShownTabs();
  const tools = useContext(WorkspaceToolsContext);
  const widened = useSidePanel(sidePanelWidened);
  const panel = useSidePanel.getState();
  const chat = chatKey(props.conversationId);
  const pages = useBrowserPages(chat);
  const web = useWebTabs(() => panel.closeTab("browser"));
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
    // The person's own web tabs, then the pages this chat's agents opened.
    if (pane === "browser" && web.tabs.length) return [...web.tabs, ...(pages?.tabs ?? [])];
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
      ...(pane === "browser" ? (pages?.tabs ?? []) : []),
    ];
  });
  // An agent's pages show beside its chat, also while the Browser pane is shut.
  if (!paneCounts.has("browser")) tabs.push(...(pages?.tabs ?? []));
  const ownTabs = active ? tools[active]?.tabs : undefined;
  const activeTabId = ownTabs?.active
    ? `${TOOL_TAB}${active}:${ownTabs.active}`
    : activeId === "browser" && (pages?.shown || web.active)
      ? (pages?.shown ?? web.active)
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
    if (isWebTab(id)) {
      web.close(id);
      if (web.tabs.length < 2 && !pages?.tabs.length) panel.closeTab("browser");
      return;
    }
    const termId = terminalTabId(id);
    if (termId) {
      if (terminalTabs.length < 2) panel.close("terminal");
      useTerminalStore.getState().closeTab(terminalChat, termId);
      return;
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
    if (active === "terminal" || activeTabId === "browser") return false;
    closeTab(activeTabId);
    return true;
  };
  const maximize = useShortcutLabel("rightPanel.toggleMaximized");
  const hide = useShortcutLabel("rightPanel.toggle");
  return (
    <FramedBar
      className="pl-(--ui-bar-inset)"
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
              if (shownTabs.some((tab) => tab.id === "browser")) panel.selectTab("browser");
              else panel.open("browser");
              return;
            }
            const termId = terminalTabId(id);
            if (termId) {
              useTerminalStore.getState().selectTab(terminalChat, termId);
              panel.select("terminal");
              return;
            }
            if (isWebTab(id)) web.show(id);
            if (id === "browser" || isWebTab(id)) {
              setBrowserExpanded(chat, false);
              panel.selectTab("browser");
              return;
            }
            panel.selectTab(id);
          }}
          onClose={closeTab}
          groups={web.groups}
          onToggleGroup={web.toggleGroup}
          onMoveGroup={web.moveGroup}
          onDropOnTab={web.join}
          onDropOnGroup={web.joinGroup}
          onReorder={(id, index, group) => {
            const ownerTabId = (tabId: string): string | undefined => {
              const own = toolTab(tabId);
              if (own) return shownTabs.find((tab) => tab.pane === own.pane)?.id;
              if (browserPageScope(tabId) || isWebTab(tabId)) return "browser";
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
            if (moveWebTab(id, nextIds, group)) return;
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
      {web.dialogs}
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
      <CoveringPanelClose
        name="Toolkit"
        shortcut={hide || undefined}
        onClose={() => panel.togglePanel()}
      />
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
