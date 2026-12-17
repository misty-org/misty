import { ToolSuspense, lazyTool } from "@misty/ui";
import { useWorkspaceViewId } from "@/features/app-windows";
import { terminalChatKey } from "@/features/agents/context-panel/terminal/terminal_store";
import { TerminalDraft } from "@/features/agents/context-panel/terminal/TerminalDraft";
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
          <TerminalDraft conversationId={conversationId}>
            <TerminalPanel chat={chat} folder={folder} />
          </TerminalDraft>
        </ToolSuspense>
      )}
    </PaneFolder>
  );
}
