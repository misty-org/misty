import { useEffect, useRef } from "react";
import type { useRemoteTargetHealth } from "@/features/editor";
import type { WorkspaceFileState } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/use_workspace_file_state";

/** Writes the files that waited for their computer, once that same computer is back. */
export function useWaitingSaves(
  health: ReturnType<typeof useRemoteTargetHealth>,
  files: WorkspaceFileState,
) {
  const wasOnline = useRef(health.online);
  useEffect(() => {
    const back = !wasOnline.current && health.online && health.isRemote;
    wasOnline.current = health.online;
    if (back && [...files.drafts.values()].some((draft) => draft.waitingOffline))
      void files.saveAll();
  }, [files, health.isRemote, health.online]);
}
