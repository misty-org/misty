import { useLayoutEffect, useMemo } from "react";
import { useBrowserPaneSync } from "@/features/agents";
import { focusToolHost, type ToolHost } from "@/features/agents/tool_host";
import { blockSideOf, type EditorBlockId, type EditorWorkspaceLayout } from "@/features/editor";
import { browserAvailable } from "@/shared/platform/os";

const hosted = new Set(["files", "changes", "terminal", "browser", "simulator"] as const);

/** Sends whatever the chat, a link or a terminal opens to the Editor's own blocks. */
export function useEditorTools({
  areas,
  conversationId,
  focused,
  showBlock,
}: {
  areas: EditorWorkspaceLayout["areas"];
  conversationId: string;
  focused: boolean;
  showBlock(block: EditorBlockId): void;
}): ToolHost {
  const host = useMemo<ToolHost>(
    () => ({
      panes: hosted,
      show: (pane) => {
        if (pane !== "tasks") showBlock(pane);
      },
    }),
    [showBlock],
  );
  useLayoutEffect(() => (focused ? focusToolHost(host) : undefined), [focused, host]);
  // Runs with the Agent block hidden too, so a page an agent opens still comes on screen.
  useBrowserPaneSync(conversationId, browserAvailable(), {
    open: Boolean(blockSideOf(areas, "browser")),
    show: () => showBlock("browser"),
  });
  return host;
}
