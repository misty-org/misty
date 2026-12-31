import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "@misty-ui/desktop";
import type { AgentProfile } from "@/shared/schemas";
import { FileVersions } from "@/features/agents/grants/FileVersions";
import { useFilesStore } from "./files/filesStore";
import { nameOf } from "./ChatActivity";
import { MemoryDialog } from "./MemoryDialog";
import { useChatDialog } from "./sidePanelStore";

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

export function ChatDialogs(props: { conversationId: string; agent: AgentProfile }) {
  const open = useChatDialog((state) => state.open);
  if (!open) return null;
  switch (open.kind) {
    case "versions":
      return <VersionsDialog path={open.path} />;
    case "memory":
      return <MemoryDialog {...props} onClose={close} />;
  }
}
