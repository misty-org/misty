import { engineName } from "@misty/agent-kit/engines/engineNames";
import { AgentLogo, GroupRow, PaneLoading, RowGroup } from "@misty-ui/mobile";
import { useAsked } from "@/state/asked";
import { useDeviceTrust } from "@/state/deviceTrustStore";

type Found = { id: string; installed: boolean; signedIn?: boolean; version?: string };

const how = ({ installed, signedIn }: Found) =>
  !installed
    ? "Not found"
    : signedIn === undefined
      ? "Installed"
      : signedIn
        ? "Signed in"
        : "Signed out";

const Rows = ({ agents, note }: { agents: readonly Found[]; note: string }) => (
  <RowGroup note={note}>
    {agents.map((agent) => (
      <GroupRow
        key={agent.id}
        label={engineName(agent.id)}
        face={<AgentLogo agent={agent.id} />}
        line={agent.installed ? agent.version : undefined}
        tone={agent.installed && agent.signedIn ? "done" : "muted"}
        value={how(agent)}
      />
    ))}
  </RowGroup>
);

/** A computer's agent apps. People install and sign in to each one there, so here they are only looked at. */
export function ComputerAgents({ id, online }: { id: string; online: boolean }) {
  const { answer, problem, reload } = useAsked(online ? id : undefined, "computer.agents", {});
  const known = useDeviceTrust(
    (state) => state.devices.find((device) => device.device_id === id)?.capabilities.providers,
  );
  if (answer)
    return <Rows agents={answer.agents} note="Install and sign in to agents on that computer." />;
  if (online)
    return (
      <PaneLoading label="Checking its agents" problem={problem} onRetry={() => void reload()} />
    );
  const last = Object.entries(known ?? {}).map(([agent, { installed, signed_in }]) => ({
    id: agent,
    installed,
    signedIn: signed_in,
  }));
  return last.length ? (
    <Rows agents={last} note="It is off now. This is how they were when it was last on." />
  ) : (
    <RowGroup>
      <GroupRow label="It is off now, so its agents can’t be looked at." lines={2} />
    </RowGroup>
  );
}
