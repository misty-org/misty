import { RefreshCw } from "lucide-react";
import {
  AgentLogo,
  ErrorState,
  OptionSelect,
  PaneLoading,
  SettingsRow,
  SettingsSection,
} from "@misty-ui/desktop";
import { ENGINE_NAMES, type EngineId } from "@misty/agent-kit/engines/engineNames";
import { askApp } from "@misty/agent-kit/host/appRequests";
import type { ComputerAgent } from "@misty/agent-kit/host/computerRequests";
import type { UnifiedDevice } from "@features/account";
import { versionText } from "@features/agents/engine-config/clis";
import { HubColumn } from "./HubColumn";
import { reportError, useDeviceAnswer } from "./hubDevice";

const nameOf = (id: string) => ENGINE_NAMES[id as EngineId] ?? id;

function factsOf(agent: ComputerAgent): string {
  if (!agent.installed) return "Not found";
  const facts = [agent.version ? versionText(agent.version) : "Installed"];
  if (agent.signedIn !== undefined) facts.push(agent.signedIn ? "signed in" : "signed out");
  return facts.join(", ");
}

async function askAgents(id: string) {
  const [computer, { agents }] = await Promise.all([
    askApp(id, "computer.settings", {}),
    askApp(id, "computer.agents", {}),
  ]);
  return {
    engines: computer.engines,
    defaultEngine: computer.settings["agents.default_engine"],
    agents,
  };
}

/** The agents on another computer. People install and sign in to them there. */
export function DeviceAgents({ device }: { device: UnifiedDevice }) {
  const { data, line, readOnly, reload, set } = useDeviceAnswer(device, "agents", () =>
    askAgents(device.id),
  );
  if (!data)
    return line ? (
      <ErrorState
        title="Agents couldn't load"
        line={line}
        action={{ label: "Try again", icon: RefreshCw, onClick: () => void reload() }}
      />
    ) : (
      <PaneLoading label="Agents" />
    );
  const pick = async (defaultEngine: string) => {
    set({ ...data, defaultEngine });
    try {
      await askApp(device.id, "computer.settings.change", {
        id: "agents.default_engine",
        value: defaultEngine,
      });
    } catch (cause) {
      reportError(cause);
      // It shows what that computer really has again.
      await reload();
    }
  };
  return (
    <HubColumn>
      <SettingsSection title="Default engine" description={line}>
        <SettingsRow label="Default engine" description="Runs everything Misty does for you there.">
          <OptionSelect
            aria-label="Default engine"
            className="w-50 max-w-full"
            value={data.defaultEngine}
            options={data.engines.map(({ id, name }) => ({
              value: id,
              icon: <AgentLogo agent={id} name={name} />,
              label: name,
            }))}
            disabled={readOnly || !data.engines.length}
            onValueChange={(next) => void pick(next)}
          />
        </SettingsRow>
      </SettingsSection>
      <SettingsSection
        title="Installed"
        description="Install agents, sign in to them and set up their channels on that computer. Their sign-ins and keys never leave it."
      >
        {data.agents.map((agent) => (
          <SettingsRow
            key={agent.id}
            label={nameOf(agent.id)}
            leading={<AgentLogo agent={agent.id} name={nameOf(agent.id)} />}
            description={factsOf(agent)}
          />
        ))}
      </SettingsSection>
    </HubColumn>
  );
}
