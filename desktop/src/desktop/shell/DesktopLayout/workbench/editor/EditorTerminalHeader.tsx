import { Plus, SquareTerminal } from "lucide-react";
import { IconButton, TabStrip } from "@misty/ui";
import type { workspaceTerminalTool } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceTerminalTool";

export function EditorTerminalHeader({
  tool,
}: {
  tool: ReturnType<typeof workspaceTerminalTool> | undefined;
}) {
  if (!tool?.tabs) return null;
  return (
    <TabStrip
      inline
      label="Terminal sessions"
      active={tool.tabs.active ?? ""}
      tabs={tool.tabs.items.map((item) => ({
        id: item.id,
        label: item.label,
        icon: <SquareTerminal aria-hidden="true" />,
        closeLabel: `Close ${item.label}`,
      }))}
      onSelect={(id) => tool.tabs?.select(id)}
      onClose={(id) => tool.tabs?.close(id)}
      after={
        <IconButton label="New terminal" onClick={() => tool.again?.()}>
          <Plus />
        </IconButton>
      }
    />
  );
}
