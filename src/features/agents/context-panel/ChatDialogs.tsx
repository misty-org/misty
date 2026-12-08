import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  ListRow,
  MenuItem,
  notify,
  RowGroupSection,
  RowGroupStack,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { ProjectMemory } from "@/features/agents/memory/ProjectMemory";
import { FileVersions } from "@/features/agents/grants/FileVersions";
import { DirectApps } from "@/features/agents/connected-apps/DirectApps";
import { computerKit, kitItemName, useComputerKit } from "@/features/agents/kit/agent_kit";
import { updateAgent } from "@/features/agents/personal/save_agent";
import { useFilesStore } from "./files/files_store";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import { mistyEngine, useEnginesList } from "@/features/agents/engines/engines_api";
import {
  accessName,
  addFolder,
  GrantMenu,
  nameOf,
  showChatFolder,
  useFolderGrants,
  useProjectName,
} from "./ChatActivity";
import { useChatDialog } from "./side_panel_store";

const close = () => useChatDialog.getState().close();

function ConnectorsDialog({ agent }: { agent: AgentProfile }) {
  const here = useComputerKit();
  const [find, setFind] = useState("");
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
          <DialogTitle>{`${agent.name}'s connectors`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            {ids.length ? (
              <RowGroupSection title="On this agent">
                {ids.map((id) => {
                  const name = kitItemName("connectors", id, here);
                  const on = chosen.includes(id);
                  const present = offered.some((item) => item.id === id);
                  return (
                    <ListRow
                      key={id}
                      label={name}
                      description={
                        on ? (present ? "On" : "Signed out on this computer") : "Off"
                      }
                      trailing={
                        on && !present ? (
                          <Button size="sm" onClick={() => setFind(name)}>
                            Sign in again
                          </Button>
                        ) : !on ? (
                          <Button
                            size="sm"
                            disabled={busy}
                            onClick={() => void save([...chosen, id])}
                          >
                            Turn on
                          </Button>
                        ) : undefined
                      }
                      menu={
                        on ? (
                          <MenuItem
                            label="Turn off"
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
            <DirectApps find={find} limit={9} />
          </RowGroupStack>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

function EnvironmentDialog({
  agent,
  conversationId,
}: {
  agent: AgentProfile;
  conversationId: string;
}) {
  const project = useProjectName(agent);
  const engines = useEnginesList().data;
  const { folder } = useChatFolder(conversationId);
  const grants = useFolderGrants(agent.id).data ?? [];
  const engineId = agent.engine || mistyEngine;
  const engine =
    engineId === mistyEngine
      ? "Misty"
      : (engines?.find((item) => item.id === engineId)?.name ?? engineId);
  const memory = Boolean(agent.project_id) && !agent.system_managed;
  return (
    <Dialog open onOpenChange={(open) => !open && close()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Environment</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            <RowGroupSection title="Project">
              <ListRow
                label={project || (agent.project_id ? "Project" : "No project")}
                description={`${agent.name} works only here, with its tasks, memory and artifacts`}
                trailing={
                  memory ? (
                    <Button
                      size="sm"
                      onClick={() => useChatDialog.getState().show({ kind: "memory" })}
                    >
                      Memory
                    </Button>
                  ) : undefined
                }
              />
            </RowGroupSection>
            <RowGroupSection title="Agent">
              <ListRow
                label={agent.name}
                description={`Runs on ${engine} on this computer`}
                trailing={
                  <Button
                    size="sm"
                    onClick={() => {
                      close();
                      requestAgentSettings(agent.id);
                    }}
                  >
                    Settings
                  </Button>
                }
              />
            </RowGroupSection>
            <RowGroupSection title="Working folder">
              <ListRow
                label="This chat's folder"
                description={folder || "Made on the first run"}
                trailing={
                  <Button size="sm" onClick={() => showChatFolder(conversationId)}>
                    Show folder
                  </Button>
                }
              />
            </RowGroupSection>
            <RowGroupSection
              title="Folders it can reach"
              count={grants.length}
              action={{ label: "Add folder", onSelect: () => void addFolder(agent.id) }}
            >
              {grants.length ? (
                grants.map((grant) => (
                  <ListRow
                    key={grant.id}
                    label={nameOf(grant.root)}
                    description={`${grant.root}, ${accessName(grant).toLowerCase()}`}
                    menu={<GrantMenu grant={grant} />}
                  />
                ))
              ) : (
                <ListRow label="Only its working folder" />
              )}
            </RowGroupSection>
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

export function ChatDialogs({ agent }: { agent: AgentProfile }) {
  const open = useChatDialog((state) => state.open);
  if (!open) return null;
  switch (open.kind) {
    case "memory":
      return (
        <Dialog open onOpenChange={(next) => !next && close()}>
          <ProjectMemory
            spaceId={agent.space_id}
            projectId={agent.system_managed ? undefined : agent.project_id || undefined}
            focus={agent}
          />
        </Dialog>
      );
    case "connectors":
      return <ConnectorsDialog agent={agent} />;
    case "versions":
      return <VersionsDialog path={open.path} />;
    case "environment":
      return <EnvironmentDialog agent={agent} conversationId={open.conversationId} />;
  }
}
