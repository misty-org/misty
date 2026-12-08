import { useEffect, useState } from "react";
import { notify, PaneLoading, SettingsRow, Switch } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { spaceAgentsAPI } from "@/features/agents/api/space_agents";

export function AgentWakeRow({ agent }: { agent: AgentProfile }) {
  const [allow, setAllow] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!agent.space_id) return;
    let current = true;
    spaceAgentsAPI
      .list(agent.space_id)
      .then(
        (found) =>
          current &&
          setAllow(found.agents.find((item) => item.agent_id === agent.id)?.allow_wake ?? false),
      )
      .catch(() => current && setAllow(false));
    return () => {
      current = false;
    };
  }, [agent.space_id, agent.id]);
  const change = async (next: boolean) => {
    setBusy(true);
    setAllow(next);
    try {
      await spaceAgentsAPI.setWake(agent.space_id, agent.id, next);
    } catch (error) {
      setAllow(!next);
      notify({
        message: error instanceof Error ? error.message : "That couldn't be changed.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };
  return (
    <SettingsRow
      label="Allow waking"
      description="A note from another agent in this Project starts a turn in its last chat"
    >
      {allow === null ? (
        <PaneLoading label="Loading Allow waking" row />
      ) : (
        <Switch
          aria-label="Allow waking"
          checked={allow}
          disabled={busy}
          onCheckedChange={(next) => void change(next)}
        />
      )}
    </SettingsRow>
  );
}
