import { useCallback, useEffect, useState } from "react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
} from "@misty/ui";
import { openAgentProfileEvent } from "@/shared/lib/open_agent_profile";
import { useAgentAccountId } from "./agent_account";
import { AgentEditor } from "./AgentEditor";
import { usePersonalAgentsStore } from "./personal_agents_store";

export function AgentProfileDialog() {
  const [agentId, setAgentId] = useState("");
  const account = useAgentAccountId();
  const agent = usePersonalAgentsStore((state) =>
    agentId ? state.agents.find((item) => item.id === agentId) : undefined,
  );
  useEffect(() => {
    const open = (event: Event) => {
      const id = (event as CustomEvent<{ agentId?: string }>).detail?.agentId ?? "";
      if (id) setAgentId(id);
    };
    window.addEventListener(openAgentProfileEvent, open);
    return () => window.removeEventListener(openAgentProfileEvent, open);
  }, []);
  const close = useCallback(() => setAgentId(""), []);
  const reload = useCallback(async () => {
    if (account) await usePersonalAgentsStore.getState().load(account);
  }, [account]);
  const status = useCallback(() => {}, []);
  return (
    <Dialog open={Boolean(agentId)} onOpenChange={(open) => !open && close()}>
      {agentId ? (
        <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
          <DialogHeader>
            <DialogTitle>{agent?.name ?? "Agent"}</DialogTitle>
          </DialogHeader>
          <DialogBody>
            {agent ? (
              <AgentEditor
                key={`${agent.id}:${agent.version}`}
                profile={agent}
                onSaved={reload}
                onRemoved={async () => {
                  await reload();
                  close();
                }}
                onStatusChange={status}
              />
            ) : (
              <EmptyState title="This agent is no longer here" />
            )}
          </DialogBody>
        </DialogContent>
      ) : null}
    </Dialog>
  );
}
