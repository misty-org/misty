import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  ListRow,
  Mark,
  hasMark,
  MenuItem,
  notify,
  RowGroupSection,
  RowGroupStack,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { MemoryModal } from "@/features/agents/memory/MemoryModal";
import { FileVersions } from "@/features/agents/grants/FileVersions";
import { DirectApps } from "@/features/agents/connected-apps/DirectApps";
import { computerKit, kitItemName, useComputerKit } from "@/features/agents/kit/agent_kit";
import { updateAgent } from "@/features/agents/personal/save_agent";
import { useFilesStore } from "./files/files_store";
import { nameOf } from "./ChatActivity";
import { useChatDialog } from "./side_panel_store";

const close = () => useChatDialog.getState().close();

function ConnectorsDialog({ agent }: { agent: AgentProfile }) {
  const here = useComputerKit();
  const [busy, setBusy] = useState(false);
  useEffect(() => void computerKit(true), []);
  const chosen = agent.connectors ?? [];
  const offered = (here?.connectors ?? []).filter(
    (item) => !agent.engine || !item.engines.length || item.engines.includes(agent.engine),
  );
  const ids = [...new Set([...chosen, ...offered.map((item) => item.id)])];
  const save = async (connectors: string[]) => {
    setBusy(true);
    try {
      await updateAgent(agent, { connectors });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "The connectors couldn't be changed.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => !open && close()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Connectors</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            {ids.length ? (
              <RowGroupSection title={agent.name}>
                {ids.map((id) => {
                  const name = kitItemName("connectors", id, here);
                  const mark = [id, name].find(hasMark);
                  const on = chosen.includes(id);
                  const present = offered.some((item) => item.id === id);
                  return (
                    <ListRow
                      key={id}
                      label={name}
                      leading={mark ? <Mark of={mark} size={18} /> : undefined}
                      description={on ? (present ? "On" : "Signed out on this device") : "Off"}
                      trailing={
                        !on && agent.can_edit !== false ? (
                          <Button
                            size="sm"
                            disabled={busy}
                            onClick={() => void save([...chosen, id])}
                          >
                            Enable
                          </Button>
                        ) : undefined
                      }
                      menu={
                        on && agent.can_edit !== false ? (
                          <MenuItem
                            label="Disable"
                            disabled={busy}
                            onSelect={() => void save(chosen.filter((each) => each !== id))}
                          />
                        ) : undefined
                      }
                    />
                  );
                })}
              </RowGroupSection>
            ) : null}
            <DirectApps />
          </RowGroupStack>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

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

export function ChatDialogs({
  agent,
  channelId,
  channelName,
}: {
  agent: AgentProfile;
  channelId: string;
  channelName?: string;
}) {
  const open = useChatDialog((state) => state.open);
  if (!open) return null;
  switch (open.kind) {
    case "memory":
      return (
        <MemoryModal
          open
          onOpenChange={(next) => !next && close()}
          spaceId={agent.space_id}
          channelId={channelId}
          channelName={channelName}
        />
      );
    case "connectors":
      return <ConnectorsDialog agent={agent} />;
    case "versions":
      return <VersionsDialog path={open.path} />;
  }
}
