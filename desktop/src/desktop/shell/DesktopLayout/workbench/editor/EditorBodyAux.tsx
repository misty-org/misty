import type { ProjectAccessClient } from "@/features/editor";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { KillTerminalDialog } from "@/desktop/shell/DesktopLayout/workbench/workspaces/KillTerminalDialog";
import {
  DockSlot,
  RetainedTerminals,
  type createTerminalDock,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/RetainedTerminals";
import { EditorGitOverlays } from "./EditorGitOverlays";
import type { useEditorReviewTabs } from "./use_editor_review_tabs";

export function EditorBodyAux({
  scope,
  workspaceId,
  folder,
  checkout,
  dock,
  terminalVisible,
  agentIds,
  activeAgentId,
  killingTitle,
  killingId,
  onClearKilling,
  onKillShell,
  projectAccess,
  reviewTabs,
}: {
  scope: string;
  workspaceId: string;
  folder?: string;
  checkout?: string;
  dock: ReturnType<typeof createTerminalDock>;
  terminalVisible: boolean;
  agentIds: readonly string[];
  activeAgentId?: string;
  killingTitle?: string;
  killingId: string | null;
  onClearKilling(): void;
  onKillShell(id: string): Promise<void>;
  projectAccess?: ProjectAccessClient;
  reviewTabs: ReturnType<typeof useEditorReviewTabs>;
}) {
  return (
    <>
      {!terminalVisible && (
        <div hidden>
          <DockSlot dock={dock} />
        </div>
      )}
      {hasTauriInternals() && agentIds.length > 0 && (
        <RetainedTerminals
          dock={dock}
          scope={scope}
          workspaceId={workspaceId}
          folder={folder ?? ""}
          ids={[...agentIds]}
          active={activeAgentId}
        />
      )}
      <KillTerminalDialog
        title={killingTitle}
        open={Boolean(killingId)}
        onClose={onClearKilling}
        onKill={async () => {
          if (killingId) await onKillShell(killingId);
        }}
      />
      {projectAccess && checkout ? (
        <EditorGitOverlays
          access={projectAccess}
          checkout={checkout}
          gitManager={reviewTabs.gitManager}
          onCloseGitManager={reviewTabs.closeGitManager}
          forcePushOpen={reviewTabs.forcePushOpen}
          onCloseForcePush={() => reviewTabs.setForcePushOpen(false)}
        />
      ) : null}
    </>
  );
}
