import { useEffect } from "react";
import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { FileVersions } from "@/features/agents/grants/FileVersions";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useFilesStore } from "./files/files_store";
import { nameOf } from "./ChatActivity";
import { useChatDialog } from "./side_panel_store";

const close = () => useChatDialog.getState().close();

function VersionsDialog({ path }: { path: string }) {
  return (
    <Dialog open onOpenChange={(open) => !open && close()}>
      <DialogContent aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Versions of ${nameOf(path)}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <FileVersions
            of={{ kind: "disk", path }}
            settled
            onRestored={() => void useFilesStore.getState().reloadFile(path)}
          />
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

export function ChatDialogs({ agent: _agent }: { agent: AgentProfile }) {
  const open = useChatDialog((state) => state.open);
  useEffect(() => {
    if (open?.kind === "memory") {
      requestOpenRoute("/memory");
      close();
    }
  }, [open]);

  if (!open || open.kind === "memory") return null;
  switch (open.kind) {
    case "versions":
      return <VersionsDialog path={open.path} />;
  }
}
