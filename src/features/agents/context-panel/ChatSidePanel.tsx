import { Maximize2, Minimize2, PanelRightOpen, PanelRightClose, Plus } from "lucide-react";
import { useState } from "react";
import { useShortcutLabel } from "@/features/shortcuts";
import { registerPanelMenu } from "./use_panel_shortcuts";
import {
  DropdownMenu,
  DropdownMenuContent,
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
  browserPageScope,
  useBrowserPages,
} from "@/features/agents/agent-browser/AgentBrowserTabs";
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
import { openRightBrowser, useToolShortcuts } from "./ChatTools";
import { sidePanelWidened, useSidePanel, type ChatPane } from "./side_panel_store";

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
  const changes = useChatChanges(conversationId);
  const totals = useChangeTotals(changes.data);
  const [kept, setKept] = useState<KeptTerminal[]>([]);
  const [open, setOpen] = useState(false);
  const shortcut = useShortcutLabel("rightPanel.new");
  const split = useShortcutLabel("tab.newBrowserSplitRight");
  const toggle = (next: boolean) => {
    setOpen(next);
    if (next)
      void terminalAPI
        .list()
        .then(setKept)
        .catch(() => setKept([]));
  };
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
        {paneOrder.map((pane) => (
          <MenuItem
            key={pane}
            icon={chatToolInfo[pane].icon}
            label={chatToolInfo[pane].name}
            shortcut={shortcuts[pane] || undefined}
            count={
              pane === "changes" && totals.files ? (
                <ToolLines added={totals.added} removed={totals.removed} />
              ) : undefined
            }
            onSelect={() => {
              if (pane === "terminal") {
                const store = useTerminalStore.getState();
                const existing = store.tabsByChat[terminalChat] ?? noTerminalTabs;
                if (existing.length > 0 && useSidePanel.getState().panes.includes("terminal")) {
                  store.newTab(terminalChat, existing[existing.length - 1].folder);
                }
              }
              useSidePanel.getState().open(pane);
            }}
          />
        ))}
        <MenuItem
          icon={PanelRightOpen}
          label="New browser tab in right split"
          shortcut={split || undefined}
          onSelect={() => openRightBrowser(conversationId)}
        />
        <KeptTerminals terminalChat={terminalChat} kept={kept} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function OpenPane(props: { pane: ChatPane; conversationId: string; agent: AgentProfile }) {
  const what = chatToolInfo[props.pane].name.toLowerCase();
  const body = (() => {
    switch (props.pane) {
      case "changes":
        return <ChangesPane key={props.conversationId} conversationId={props.conversationId} />;
      case "browser":
        return <BrowserPane conversationId={props.conversationId} />;
      case "files":
        return <FilesPane conversationId={props.conversationId} agent={props.agent} />;
      case "terminal":
        return <TerminalPane conversationId={props.conversationId} />;
      case "sideChat":
        return <SideChatPane conversationId={props.conversationId} agent={props.agent} />;
      case "tasks":
        return <TasksPane conversationId={props.conversationId} />;
    }
  })();
  return (
    <ToolSuspense label={`Loading ${what}`} what={what}>
      {body}
    </ToolSuspense>
  );
}

export function ChatSidePanelHeader(props: { conversationId: string }) {
  const panes = useSidePanel((state) => state.panes);
  const active = useSidePanel((state) => state.active) ?? panes[0] ?? null;
  const widened = useSidePanel(sidePanelWidened);
  const panel = useSidePanel.getState();
  const pages = useBrowserPages(chatKey(props.conversationId), {
    reveal: () => panel.select("browser"),
    onEmpty: () => panel.close("browser"),
  });
  const terminalChat = terminalChatKey(props.conversationId, useWorkspaceViewId());
  const terminalTabs = useTerminalStore(
    (state) => state.tabsByChat[terminalChat] ?? noTerminalTabs,
  );
  const activeTerminalId = useTerminalStore((state) => state.activeByChat[terminalChat]);
  const terminalLive = useTerminalLive((state) => state.byId);
  const shownTerminalId =
    terminalTabs.find((tab) => tab.id === activeTerminalId)?.id ??
    terminalTabs[terminalTabs.length - 1]?.id;
  const tabs = panes.flatMap((pane) => {
    if (pane === "browser" && pages) return pages.tabs;
    if (pane === "terminal" && terminalTabs.length) {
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
    return [
      {
        id: pane,
        label: chatToolInfo[pane].name,
        icon: <Icon aria-hidden="true" />,
        closeLabel: `Close ${chatToolInfo[pane].name.toLowerCase()}`,
      },
    ];
  });
  const activeTabId =
    active === "browser" && pages
      ? pages.shown
      : active === "terminal" && shownTerminalId
        ? TERMINAL_TAB + shownTerminalId
        : active;
  const closeTab = (id: string) => {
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
    panel.close(id as ChatPane);
  };
  const closeActive = () => {
    const state = useSidePanel.getState();
    if (
      !activeTabId ||
      !active ||
      (state.active ?? state.panes[0]) !== active ||
      !state.panes.includes(active) ||
      !tabs.some((tab) => tab.id === activeTabId && tab.closeLabel)
    )
      return false;
    // Closing terminal tabs destroys live sessions. Keep that action explicit.
    if (active === "terminal" || (active === "browser" && !pages)) return false;
    closeTab(activeTabId);
    return true;
  };
  const maximize = useShortcutLabel("rightPanel.toggleMaximized");
  const hide = useShortcutLabel("rightPanel.toggle");
  return (
    <TabStrip
      label="Panes"
      bordered={false}
      tabs={tabs}
      active={activeTabId}
      onSelect={(id) => {
        const scope = browserPageScope(id);
        if (scope) {
          pages?.show(scope);
          panel.select("browser");
          return;
        }
        const termId = terminalTabId(id);
        if (termId) {
          useTerminalStore.getState().selectTab(terminalChat, termId);
          panel.select("terminal");
          return;
        }
        panel.select(id as ChatPane);
      }}
      onClose={closeTab}
      after={
        <PaneMenu
          conversationId={props.conversationId}
          terminalChat={terminalChat}
          closeActive={closeActive}
        />
      }
      end={
        <>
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
            label="Hide the side panel"
            shortcut={hide || undefined}
            onClick={() => panel.hide()}
          >
            <PanelRightClose />
          </IconButton>
        </>
      }
    />
  );
}

export function ChatSidePanel(props: { conversationId: string; agent: AgentProfile }) {
  const panes = useSidePanel((state) => state.panes);
  const active = useSidePanel((state) => state.active) ?? panes[0] ?? null;
  const panel = useSidePanel.getState();
  const shortcuts = useToolShortcuts();
  const changes = useChatChanges(props.conversationId);
  const totals = useChangeTotals(changes.data);
  return (
    <section
      data-workspace-side-panel=""
      aria-label="Side panel"
      className="relative flex min-h-0 min-w-0 flex-1 flex-col"
    >
      {active ? (
        <OpenPane
          key={active}
          pane={active}
          conversationId={props.conversationId}
          agent={props.agent}
        />
      ) : (
        <Toolkit
          tools={paneOrder.map((pane) => ({
            id: pane,
            label: chatToolInfo[pane].name,
            icon: chatToolInfo[pane].icon,
            shortcut: shortcuts[pane] || undefined,
            badge:
              pane === "changes" && totals.files ? (
                <ToolLines added={totals.added} removed={totals.removed} />
              ) : undefined,
            onSelect: () => panel.open(pane),
          }))}
        />
      )}
    </section>
  );
}
