import { useState } from "react";
import { notify } from "@misty/ui";
import {
  EditorGitManagerDialog,
  GitActionPreviewDialog,
  type GitManagerTab,
  type ProjectAccessClient,
} from "@/features/editor";
import { checkoutChanged } from "@/shared/lib/checkout_updates";

export function EditorGitOverlays({
  access,
  checkout,
  gitManager,
  onCloseGitManager,
  forcePushOpen,
  onCloseForcePush,
}: {
  access: ProjectAccessClient;
  checkout: string;
  gitManager: { open: boolean; tab: GitManagerTab; initialRef?: string };
  onCloseGitManager(): void;
  forcePushOpen: boolean;
  onCloseForcePush(): void;
}) {
  const [forcePushing, setForcePushing] = useState(false);

  return (
    <>
      <EditorGitManagerDialog
        open={gitManager.open}
        initialTab={gitManager.tab}
        initialRef={gitManager.initialRef}
        access={access}
        root={checkout}
        onClose={onCloseGitManager}
      />
      <GitActionPreviewDialog
        open={forcePushOpen}
        access={access}
        request={{ kind: "forcePush" }}
        confirmLabel="Safe force push"
        danger
        busy={forcePushing}
        onClose={onCloseForcePush}
        onConfirm={() => {
          setForcePushing(true);
          void access
            .gitPushSafe({ forceWithLease: true })
            .then((res) => {
              checkoutChanged(checkout);
              onCloseForcePush();
              notify({
                message: "Safe force push completed.",
                action: res.recoveryPoint
                  ? {
                      label: "Undo",
                      onSelect: () =>
                        void access
                          .gitRecoveryUndo(res.recoveryPoint!.id)
                          .then(() => checkoutChanged(checkout)),
                    }
                  : undefined,
              });
            })
            .catch((err: unknown) => {
              notify({
                tone: "error",
                message: err instanceof Error ? err.message : String(err),
              });
            })
            .finally(() => setForcePushing(false));
        }}
      />
    </>
  );
}
