import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { MemoryModal } from "@/features/agents/memory/MemoryModal";
import { FileVersions } from "@/features/agents/grants/FileVersions";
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

export function ChatDialogs({ agent }: { agent: AgentProfile }) {
  const open = useChatDialog((state) => state.open);
  if (!open) return null;
  switch (open.kind) {
    case "memory":
      return <MemoryModal spaceId={agent.space_id} onClose={close} />;
    case "versions":
      return <VersionsDialog path={open.path} />;
  }
}
