import { useEffect, useState } from "react";
import { SquareArrowOutUpRight, GitBranch, RefreshCw } from "lucide-react";
import { PaneLoading, IconButton, NavRow, NavRowLabel, Text } from "@misty/ui";
import { useFavoriteEditor, repositoryForgeAPI } from "@/features/agents/project_repository";
import {
  currentProfile,
  currentWindowId,
  spaceWindow,
  useWorkspaceViewFocused,
  useWorkspaceViewId,
} from "@/features/app-windows";
import { globalScopeKey, navigationKey } from "@/desktop/shell/DesktopLayout/shell_modes";
import { useFileTarget } from "./files/workspace_file_target";
import { lastSegment, type WorkspaceFolder } from "./workspace_folder";

export function WorkspaceCheckout({
  folder,
  busy,
  onReview,
  onRefresh,
}: {
  folder: WorkspaceFolder;
  busy: boolean;
  onReview(): void;
  onRefresh(): void;
}) {
  const [summary, setSummary] = useState<{ folder: WorkspaceFolder; line: string }>();
  useEffect(() => {
    if (!folder.git) return;
    let current = true;
    void repositoryForgeAPI.status(folder.path).then(
      (status) => {
        if (!current) return;
        const count = new Set([
          ...status.staged.map((file) => file.path),
          ...status.unstaged.map((file) => file.path),
          ...status.untracked,
        ]).size;
        const line = [
          count === 0 ? "Clean" : count === 1 ? "1 changed file" : count + " changed files",
          status.ahead ? "↑" + status.ahead : "",
          status.behind ? "↓" + status.behind : "",
        ]
          .filter(Boolean)
          .join(", ");
        setSummary({ folder, line });
      },
      () => {
        if (current) setSummary({ folder, line: "Refresh status" });
      },
    );
    return () => {
      current = false;
    };
  }, [folder]);
  const { git } = folder;
  if (!git)
    return (
      <Text size="meta" tone="muted" wrap>
        {folder.path}
      </Text>
    );
  return (
    <div className="-mx-2 flex min-w-0 items-center gap-1">
      <NavRow className="min-w-0 flex-1 px-2" disabled={busy} onClick={onReview}>
        <GitBranch />
        <NavRowLabel className="min-w-0 flex-1">
          {lastSegment(folder.path)}, {git.branch || "Detached HEAD"}
        </NavRowLabel>
        {summary?.folder === folder ? (
          <Text size="meta" tone="muted" className="shrink-0 tabular-nums">
            {summary.line}
          </Text>
        ) : (
          <PaneLoading inline label="Checking changes" />
        )}
      </NavRow>
      <div className="flex flex-none items-center pr-1">
        <CheckoutEditor folder={folder.path} busy={busy} />
        <IconButton size="sm" disabled={busy} label="Refresh checkout" onClick={onRefresh}>
          <RefreshCw />
        </IconButton>
      </div>
    </div>
  );
}

// Only the active workspace's verified local root can handle this command.
function CheckoutEditor({ folder, busy }: { folder: string; busy: boolean }) {
  const source = useFileTarget((state) => state.source);
  const focused = useWorkspaceViewFocused();
  const view = useWorkspaceViewId();
  const available =
    !busy && focused && !!source && source.viewId === view && source.root === folder;
  const space = available ? spaceWindow().spaceId : null;
  const current = () =>
    !!(
      available &&
      useFileTarget.getState().source === source &&
      (globalScopeKey(source.account, currentProfile().id, currentWindowId()) === source.scope ||
        navigationKey(source.account, currentProfile().id, currentWindowId(), space) ===
          source.scope)
    );
  const editor = useFavoriteEditor({
    account: source?.account ?? "",
    space,
    scope: available ? JSON.stringify([source.scope, source.id, view, folder]) : "",
    focused: current,
    current,
    resolve: async () => folder,
  });
  if (!available) return null;
  return (
    <>
      <IconButton
        size="sm"
        label="Open checkout in editor"
        shortcut={editor.shortcut || undefined}
        onClick={() => editor.begin()}
      >
        <SquareArrowOutUpRight />
      </IconButton>
      {editor.dialog}
    </>
  );
}
