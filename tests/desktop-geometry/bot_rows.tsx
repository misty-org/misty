import {
  AgentFace,
  ContextMenu,
  ContextMenuTrigger,
  IconButton,
  MenuItem,
  NavRow,
  RowActions,
  RowTools,
  TooltipProvider,
  WorkbenchBotRow,
  WorkbenchBotGroup,
  WorkbenchSidebar,
} from "@misty/ui";
import { Plus, Settings2 } from "lucide-react";

/** Render the two real row shapes, including nested session menus and tools. */
export function BotRows() {
  const face = <AgentFace size="sm" mark="engine:claude" />;
  const open = () => {};
  return (
    <div hidden data-bot-rows-check="">
      <TooltipProvider>
        <div className="flex h-screen min-h-0 flex-col" data-shell-mode="workbench">
          <WorkbenchSidebar
            state={{ sort: "default", pinned: [], collapsed: [] }}
            onChange={open}
            sections={[
              {
                id: "agents",
                title: "Bots",
                rows: [
                  {
                    id: "session:main",
                    title: "main",
                    icon: null,
                    onOpen: open,
                    content: (
                      <div className="flex min-w-0 flex-col">
                        <WorkbenchBotGroup name="main" current expanded onToggle={open}>
                          <div className="group/row relative flex flex-col">
                            <ContextMenu>
                              <ContextMenuTrigger asChild>
                                <NavRow face current onClick={open}>
                                  <WorkbenchBotRow
                                    name="main"
                                    line="Claude Code"
                                    avatar={face}
                                    updatedAt={Date.now() - 3600000}
                                  />
                                </NavRow>
                              </ContextMenuTrigger>
                            </ContextMenu>
                            <RowTools reveal="cover" ground="chrome">
                              <IconButton label="Agent settings">
                                <Settings2 />
                              </IconButton>
                              <IconButton label="New thread">
                                <Plus />
                              </IconButton>
                              <RowActions label="Channel actions">
                                <MenuItem label="Edit channel" onSelect={open} />
                              </RowActions>
                            </RowTools>
                          </div>
                        </WorkbenchBotGroup>
                      </div>
                    ),
                  },
                  {
                    id: "agent:core",
                    title: "Core",
                    icon: null,
                    onOpen: open,
                    face: (
                      <WorkbenchBotRow
                        name="Core"
                        line="Shared companion for this Space"
                        avatar={face}
                      />
                    ),
                  },
                  {
                    id: "agent:busy",
                    title: "Working",
                    icon: null,
                    onOpen: open,
                    face: (
                      <WorkbenchBotRow name="Working" line="Running" avatar={face} working unread />
                    ),
                  },
                ],
              },
            ]}
          />
        </div>
      </TooltipProvider>
    </div>
  );
}
