import { useEffect, useState } from "react";
import {
  Button,
  ChoiceGroup,
  ConfirmDeleteDialog,
  FieldError,
  Input,
  MenuItem,
  OptionSelect,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import { spaceAgentsAPI, type SpaceAgent } from "@/features/agents/api/space_agents";
import { useDefaultEngine } from "@/features/agents/engines/default_engine";
import { computerKit, engineNames } from "@/features/agents/kit/agent_kit";
import { mcpAPI, useMcpInventory } from "@/features/engine-config/mcp";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { SpaceHub } from "./hub_api";
import { setHubServers } from "./hub_channel";
import { hubServers, splitCommand, type HubServer } from "./hub_servers";

type Transport = "stdio" | "http";

const errorText = (error: unknown, fallback: string) =>
  error instanceof Error && error.message ? error.message : fallback;

export function HubToolsSection({ spaceId, hub }: { spaceId: string; hub: SpaceHub }) {
  const { inventory, loading, reload } = useMcpInventory(null);
  const { choices: engines } = useDefaultEngine();
  const [agent, setAgent] = useState<SpaceAgent | null>(null);
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState("");
  const [transport, setTransport] = useState<Transport>("stdio");
  const [target, setTarget] = useState("");
  const [engine, setEngine] = useState("");
  const [addError, setAddError] = useState("");
  const [removing, setRemoving] = useState<HubServer | null>(null);

  useEffect(() => {
    let live = true;
    void spaceAgentsAPI
      .list(spaceId)
      .then(({ agents }) => {
        if (live) setAgent(agents.find((item) => item.agent_id === hub.agent_id) ?? null);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [spaceId, hub.agent_id]);

  if (!hasTauriInternals() || !hub.agent_id) return null;

  const used = agent?.mcp_servers ?? [];
  const servers = hubServers(inventory, used);
  const canEdit = Boolean(agent?.can_edit);
  const addEngine = engine || agent?.engine_id || engines[0]?.id || "";

  const use = async (names: string[]) => {
    if (!agent) return;
    const saved = await setHubServers(spaceId, hub, names);
    setAgent(saved);
  };

  const toggle = async (server: string, on: boolean) => {
    setBusy(true);
    try {
      await use(on ? [...used, server] : used.filter((item) => item !== server));
    } catch (error) {
      notify({ message: errorText(error, "Couldn't change Hub's servers"), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const add = async () => {
    const serverName = name.trim();
    const [command = "", ...args] = splitCommand(target);
    setBusy(true);
    setAddError("");
    try {
      await mcpAPI.add({
        engine: addEngine,
        name: serverName,
        target:
          transport === "stdio" ? { transport, command, args } : { transport, url: target.trim() },
        env: [],
        headers: [],
      });
      setName("");
      setTarget("");
      await Promise.all([reload(), computerKit(true)]);
      if (canEdit && !used.includes(serverName)) await use([...used, serverName]);
    } catch (error) {
      setAddError(errorText(error, "Couldn't add the server"));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (server: HubServer) => {
    for (const id of server.engines) await mcpAPI.remove(id, server.name);
    await Promise.all([reload(), computerKit(true)]);
    if (canEdit && used.includes(server.name))
      await use(used.filter((item) => item !== server.name));
  };

  return (
    <>
      <SettingsSection title="MCP servers">
        {loading && !inventory ? (
          <PaneLoading label="MCP servers" inline />
        ) : servers.length === 0 ? (
          <div className="px-3 py-2">
            <Text size="meta" tone="muted">
              No MCP servers on this computer.
            </Text>
          </div>
        ) : (
          servers.map((server) => (
            <SettingsRow
              key={server.name}
              compact
              label={server.name}
              description={
                server.engines.length
                  ? server.engines.map((id) => engineNames[id] ?? id).join(", ")
                  : "Not on this computer"
              }
              menu={
                server.engines.length ? (
                  <MenuItem
                    label="Remove from this computer"
                    onSelect={() => setRemoving(server)}
                  />
                ) : undefined
              }
            >
              <Switch
                aria-label={`Hub uses ${server.name}`}
                checked={used.includes(server.name)}
                disabled={busy || !canEdit}
                onCheckedChange={(on) => void toggle(server.name, on)}
              />
            </SettingsRow>
          ))
        )}
      </SettingsSection>

      <SettingsSection title="Add a server">
        <SettingsRow label="Name" stacked>
          <Input
            aria-label="Server name"
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </SettingsRow>
        <SettingsRow label="Connects by" stacked>
          <ChoiceGroup
            label="Connects by"
            value={transport}
            options={[
              { value: "stdio", label: "Command" },
              { value: "http", label: "Web address" },
            ]}
            onChange={setTransport}
          />
        </SettingsRow>
        <SettingsRow label={transport === "stdio" ? "Command" : "Web address"} stacked>
          <Input
            aria-label={transport === "stdio" ? "Command" : "Web address"}
            value={target}
            onChange={(event) => setTarget(event.target.value)}
          />
          <FieldError message={addError || undefined} />
        </SettingsRow>
        <SettingsRow compact label="Engine">
          <OptionSelect
            aria-label="Engine"
            value={addEngine}
            options={engines.map((item) => ({ value: item.id, label: item.name }))}
            onValueChange={setEngine}
          />
        </SettingsRow>
        <div className="flex justify-end px-3 pb-3">
          <Button
            variant="primary"
            size="md"
            disabled={busy || !name.trim() || !target.trim() || !addEngine}
            onClick={() => void add()}
          >
            Add
          </Button>
        </div>
      </SettingsSection>

      {removing ? (
        <ConfirmDeleteDialog
          open
          onOpenChange={(open) => !open && setRemoving(null)}
          title={`Remove "${removing.name}"?`}
          what={`It's removed from ${removing.engines
            .map((id) => engineNames[id] ?? id)
            .join(" and ")} on this computer, not only from Hub.`}
          confirmLabel="Remove"
          onConfirm={() => remove(removing)}
        />
      ) : null}
    </>
  );
}
