import { useEffect, useMemo, useState } from "react";
import {
  AgentLogo,
  FieldError,
  Input,
  OptionSelect,
  SettingsRow,
  SettingsSection,
  Stepper,
  Textarea,
} from "@misty/ui";
import type { MachineSize } from "@misty/work/build/machines";
import type { SwarmSetup } from "@misty/work/build/swarms";
import { effortLabel, modelEfforts, modelNamed } from "@misty/work/engines/engine_models";
import { agentIdOf, hasChat } from "@misty/work/engines/engine_names";
import {
  useEnginesList,
  type InstalledTerminalAgent,
  type TerminalAgentId,
} from "@/features/agents";
import { useAllEngineModels } from "@/desktop/shell/DesktopLayout/build-page/engine_model_catalog";
import {
  OWN_COMPUTER_LINE,
  sizeName,
} from "@/desktop/shell/DesktopLayout/build-page/machine/machine_words";
import { useAgentsOn } from "@/desktop/shell/DesktopLayout/build-page/workspaces/elsewhere/agents_elsewhere";
import {
  availableExtraAgents,
  workspaceAgents,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_agent_catalog";
import { useSavedText } from "./use_swarms";

export const usualSetup: SwarmSetup = {
  max_running: 3,
  token_limit: null,
  engine: "",
  model: "",
  effort: "",
  place: "worktree",
  machine_size: "",
  instructions: "",
};

const LEAST_LIMIT = 10_000;
/** What the computer takes, counted in bytes there. */
const MOST_INSTRUCTIONS = 4_000;

interface AgentChoice {
  id: string;
  name: string;
}

/** The agents a swarm's chats can use on their computer. */
function useAgentChoices(scope: string, host: string | null): AgentChoice[] {
  const here = useEnginesList();
  const there = useAgentsOn(host ?? undefined);
  const [extras, setExtras] = useState<InstalledTerminalAgent[]>([]);
  useEffect(() => {
    if (host) return;
    let over = false;
    void availableExtraAgents(scope).then((found) => {
      if (!over) setExtras(found);
    });
    return () => {
      over = true;
    };
  }, [host, scope]);
  return useMemo(() => {
    if (host)
      return (there.agents ?? [])
        .filter((agent) => hasChat(agent.id))
        .map(({ id, name }) => ({ id, name }));
    return workspaceAgents(here.data, extras)
      .filter((agent) => agent.installed && !agent.unavailable)
      .map(({ id, name }) => ({ id, name }));
  }, [extras, here.data, host, there.agents]);
}

function limitOf(text: string): number | null | undefined {
  const plain = text.replace(/[\s,.]/g, "");
  if (!plain) return null;
  const limit = Number(plain);
  return Number.isSafeInteger(limit) && limit >= LEAST_LIMIT ? limit : undefined;
}

/** How a swarm works. Each change is given on at once, the texts shortly after the last key. */
export function SwarmSetupFields({
  scope,
  host,
  setup,
  mostRunning = 12,
  disabled = false,
  onLimitProblem,
  onChange,
}: {
  scope: string;
  host: string | null;
  setup: SwarmSetup;
  mostRunning?: number;
  disabled?: boolean;
  /** Told whether the token limit in the field can't be used, so nothing starts without the limit that was meant. */
  onLimitProblem?(wrong: boolean): void;
  onChange(change: Partial<SwarmSetup>): void;
}) {
  const agents = useAgentChoices(scope, host);
  const chosen = useMemo(
    () => (setup.engine ? [{ value: setup.engine as TerminalAgentId }] : []),
    [setup.engine],
  );
  const models = useAllEngineModels(chosen, host ?? undefined)?.[setup.engine] ?? [];
  const model = modelNamed(models, setup.model);
  const efforts = modelEfforts(setup.engine, model);
  const [limitError, setLimitError] = useState("");
  const limit = useSavedText(
    setup.token_limit === null ? "" : String(setup.token_limit),
    (text) => {
      const next = limitOf(text);
      setLimitError(
        next === undefined
          ? `Give a whole number, ${LEAST_LIMIT.toLocaleString()} or more. Leave it empty for no limit.`
          : "",
      );
      onLimitProblem?.(next === undefined);
      if (next !== undefined && next !== setup.token_limit) onChange({ token_limit: next });
    },
  );
  const instructions = useSavedText(setup.instructions, (text) =>
    onChange({ instructions: text.trim() }),
  );
  // What was chosen stays in sight, also when the list isn't here or doesn't have it.
  const listed = <T extends string>(options: { value: T; label: string }[], value: string) =>
    !value || options.some((option) => option.value === value)
      ? options
      : [...options, { value: value as T, label: value }];

  const shownAgents =
    !setup.engine || agents.some((agent) => agent.id === setup.engine)
      ? agents
      : [...agents, { id: setup.engine, name: setup.engine }];

  return (
    <>
      <SettingsSection title="How it works">
        <SettingsRow label="Chats at once" description="The others wait in line.">
          <Stepper
            label="Chats at once"
            size="sm"
            min={1}
            max={mostRunning}
            value={setup.max_running}
            disabled={disabled}
            onChange={(max_running) => onChange({ max_running })}
          />
        </SettingsRow>
        <SettingsRow
          label="Token limit"
          description="For all its chats together. At the limit it pauses until you raise it."
        >
          <div className="grid justify-items-end gap-1">
            <Input
              aria-label="Token limit"
              aria-invalid={limitError ? true : undefined}
              inputMode="numeric"
              placeholder="No limit"
              disabled={disabled}
              {...limit}
            />
            <FieldError message={limitError} />
          </div>
        </SettingsRow>
        <SettingsRow label="Agent">
          <OptionSelect
            aria-label="Agent"
            disabled={disabled}
            value={setup.engine}
            onValueChange={(engine) => onChange({ engine, model: "", effort: "" })}
            options={[
              { value: "", label: "The coordinator picks" },
              ...shownAgents.map((agent) => ({
                value: agent.id,
                label: agent.name,
                icon: <AgentLogo agent={agentIdOf(agent.id)} />,
              })),
            ]}
          />
        </SettingsRow>
        {setup.engine ? (
          <SettingsRow label="Model" sub>
            <OptionSelect
              aria-label="Model"
              disabled={disabled}
              value={setup.model}
              onValueChange={(next) => onChange({ model: next, effort: "" })}
              options={[
                { value: "", label: "The agent’s own" },
                ...listed(
                  models.map(({ id, label }) => ({ value: id, label })),
                  setup.model,
                ),
              ]}
            />
          </SettingsRow>
        ) : null}
        {efforts.length ? (
          <SettingsRow label="Effort" sub>
            <OptionSelect
              aria-label="Effort"
              disabled={disabled}
              value={setup.effort}
              onValueChange={(effort) => onChange({ effort })}
              options={[
                { value: "", label: "The model’s own" },
                ...listed(
                  efforts.map((level) => ({ value: level, label: effortLabel(level, model) })),
                  setup.effort,
                ),
              ]}
            />
          </SettingsRow>
        ) : null}
        <SettingsRow
          label="Where they work"
          description={setup.place === "machine" ? OWN_COMPUTER_LINE : undefined}
        >
          <OptionSelect
            aria-label="Where they work"
            disabled={disabled}
            value={setup.place}
            onValueChange={(place) => onChange({ place: place as SwarmSetup["place"] })}
            options={[
              { value: "worktree", label: "A worktree each" },
              { value: "machine", label: "Their own computer each" },
            ]}
          />
        </SettingsRow>
        {setup.place === "machine" ? (
          <SettingsRow label="Size" sub>
            <OptionSelect
              aria-label="Size"
              disabled={disabled}
              value={setup.machine_size}
              onValueChange={(size) => onChange({ machine_size: size as MachineSize | "" })}
              options={[
                { value: "", label: "The usual one" },
                ...(Object.keys(sizeName) as MachineSize[]).map((size) => ({
                  value: size,
                  label: sizeName[size],
                })),
              ]}
            />
          </SettingsRow>
        ) : null}
      </SettingsSection>
      <SettingsSection title="Standing instructions">
        <SettingsRow label="Every chat of the swarm is told this" stacked>
          <Textarea
            aria-label="Standing instructions"
            rows={3}
            maxLength={MOST_INSTRUCTIONS}
            disabled={disabled}
            placeholder="For example: small commits, and no new packages"
            {...instructions}
          />
        </SettingsRow>
      </SettingsSection>
    </>
  );
}
