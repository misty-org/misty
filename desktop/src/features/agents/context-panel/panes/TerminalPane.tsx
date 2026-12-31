import { ToolSuspense, lazyTool } from "@misty-ui/desktop";
import { useWorkspaceViewId } from "@/features/app-windows";
import { terminalChatKey } from "@/features/agents/context-panel/terminal/terminalStore";
import { PaneFolder } from "./PaneFolder";

const TerminalPanel = lazyTool(
  () => import("@/features/agents/context-panel/terminal/TerminalPanel"),
);

export default function TerminalPane({ conversationId }: { conversationId: string }) {
  const chat = terminalChatKey(conversationId, useWorkspaceViewId());
  return (
    <PaneFolder conversationId={conversationId}>
      {(folder) => (
        <ToolSuspense label="Loading the terminal" what="the terminal">
          <TerminalPanel chat={chat} folder={folder} />
        </ToolSuspense>
      )}
    </PaneFolder>
  );
}
