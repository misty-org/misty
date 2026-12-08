import { Maximize2, Minimize2, PanelRightClose, Plus } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuItem,
  MenuTrigger,
  TabStrip,
  ToolLines,
  ToolSuspense,
  lazyTool,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { browserPageScope, useBrowserPages } from "@/features/agents/agent-browser/AgentBrowserTabs";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { useChangeTotals, useChatChanges } from "./chat_activity_api";
import { chatToolInfo, paneOrder } from "./chat_tools";
import { useToolShortcuts } from "./ChatTools";
import { useSidePanel, type ChatPane } from "./side_panel_store";

const ChangesPane = lazyTool(() => import("./panes/ChangesPane"));
const BrowserPane = lazyTool(() => import("./panes/BrowserPane"));
const FilesPane = lazyTool(() => import("./panes/FilesPane"));
const TerminalPane = lazyTool(() => import("./panes/TerminalPane"));
const SideChatPane = lazyTool(() => import("./panes/SideChatPane"));
const TasksPane = lazyTool(() => import("./panes/TasksPane"));

function PaneMenu({ conversationId }: { conversationId: string }) {
  const shortcuts = useToolShortcuts();
  const changes = useChatChanges(conversationId);
  const totals = useChangeTotals(changes.data);
  return (
    <DropdownMenu>
      <MenuTrigger iconOnly icon={Plus} label="Open a pane" />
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
            onSelect={() => useSidePanel.getState().open(pane)}
          />
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function OpenPane(props: { pane: ChatPane; conversationId: string; agent: AgentProfile }) {
  const what = chatToolInfo[props.pane].name.toLowerCase();
  const body = (() => {
    switch (props.pane) {
      case "changes":
        return <ChangesPane conversationId={props.conversationId} />;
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

export function ChatSidePanel(props: { conversationId: string; agent: AgentProfile }) {
  const panes = useSidePanel((state) => state.panes);
  const active = useSidePanel((state) => state.active) ?? panes[0] ?? null;
  const widened = useSidePanel((state) => state.widened);
  const panel = useSidePanel.getState();
  const pages = useBrowserPages(chatKey(props.conversationId));
  const tabs = panes.flatMap((pane) => {
    if (pane === "browser" && pages) return pages.tabs;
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
  return (
    <section aria-label="Side panel" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <TabStrip
        label="Panes"
        tabs={tabs}
        active={active === "browser" && pages ? pages.shown : active}
        onSelect={(id) => {
          const scope = browserPageScope(id);
          if (scope) pages?.show(scope);
          panel.select(scope ? "browser" : (id as ChatPane));
        }}
        onClose={(id) => {
          const scope = browserPageScope(id);
          if (!scope) return panel.close(id as ChatPane);
          if (pages && pages.tabs.length < 2) panel.close("browser");
          void pages?.close(scope);
        }}
        after={<PaneMenu conversationId={props.conversationId} />}
        end={
          <>
            <IconButton
              label={widened ? "Restore width" : "Widen"}
              aria-pressed={widened}
              onClick={() => panel.toggleWidened()}
            >
              {widened ? <Minimize2 /> : <Maximize2 />}
            </IconButton>
            <IconButton label="Hide the side panel" onClick={() => panel.hide()}>
              <PanelRightClose />
            </IconButton>
          </>
        }
      />
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        {active ? (
          <OpenPane
            key={active}
            pane={active}
            conversationId={props.conversationId}
            agent={props.agent}
          />
        ) : null}
      </div>
    </section>
  );
}
