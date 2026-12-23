import {
  EditorGitManagerDialog,
  type GitManagerTab,
  type ProjectAccessClient,
} from "@/features/editor";
import { hasPendingEditsIn } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/pending_edits";

export function EditorGitOverlays({
  access,
  checkout,
  gitManager,
  onCloseGitManager,
}: {
  access: ProjectAccessClient;
  checkout: string;
  gitManager: { open: boolean; tab: GitManagerTab; initialRef?: string };
  onCloseGitManager(): void;
}) {
  return (
    <EditorGitManagerDialog
      open={gitManager.open}
      initialTab={gitManager.tab}
      initialRef={gitManager.initialRef}
      access={access}
      root={checkout}
      hasPendingEdits={() => hasPendingEditsIn(checkout)}
      onClose={onCloseGitManager}
    />
  );
}
