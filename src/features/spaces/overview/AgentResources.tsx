import { useEffect, useState } from "react";
import {
  hasMark,
  Mark,
  Checkbox,
  EmptyState,
  ListRow,
  PaneLoading,
  RowGroup,
  SettingsRow,
  Text,
} from "@misty/ui";
import { hubAPI } from "@/features/spaces/agent_workspace/hub_api";
import { useSpaceResource } from "@/features/spaces/api/space_resource";
import { skillOptions } from "@/features/spaces/agent_workspace/hub_options";
import { personalRequest, type AgentDraft, type DirectoryAgent } from "./agent_directory";
import { computerKitPort } from "./section_ports";

const noLocalTools = () => ({ mcp_servers: [], connectors: [] });

export function AgentResources({
  preview,
  page,
  draft,
  disabled,
  update,
}: {
  preview: boolean;
  page: "Skills" | "Tools" | "Connectors";
  draft: AgentDraft;
  disabled: boolean;
  update(patch: Partial<AgentDraft>): void;
}) {
  const useLocalTools = computerKitPort.maybe() ?? noLocalTools;
  const inventory = useLocalTools();
  const key = page === "Skills" ? "skills" : page === "Tools" ? "mcp_servers" : "connectors";
  const available =
    key === "skills"
      ? skillOptions
      : (inventory?.[key] ?? [])
          .filter(
            (item) =>
              (key === "mcp_servers" && !preview) ||
              !draft.engine_id ||
              !item.engines.length ||
              item.engines.includes(draft.engine_id),
          )
          .map((item) => ({ value: item.id, label: item.name }));
  const logo = (id: string, label: string) => {
    if (page === "Skills") return undefined;
    const mark = [id, label].find(hasMark);
    return mark ? <Mark of={mark} /> : undefined;
  };
  const entries = new Map(available.map((item) => [item.value, item.label]));
  const chosen = draft[key];
  for (const id of chosen) if (!entries.has(id)) entries.set(id, id);
  if (!entries.size && !inventory) return <PaneLoading label={"Loading " + page.toLowerCase()} />;
  if (!entries.size)
    return <EmptyState title={"No " + page.toLowerCase() + " available on this device"} />;
  if (preview)
    return (
      <>
        <Text wrap tone="muted" size="meta">
          {page === "Skills"
            ? "Skills can be assigned to agents in a shared space."
            : "Available on this device. Personal agents can’t save a custom selection."}
        </Text>
        <div>
          {[...entries].map(([id, label]) => (
            <ListRow label={label} key={id} leading={logo(id, label)} />
          ))}
        </div>
      </>
    );
  return (
    <div>
      {[...entries].map(([id, label]) => (
        <SettingsRow key={id} compact label={label} leading={logo(id, label)}>
          <Checkbox
            aria-label={label}
            disabled={disabled}
            checked={chosen.includes(id)}
            onCheckedChange={(checked) =>
              update({ [key]: checked ? [...chosen, id] : chosen.filter((value) => value !== id) })
            }
          />
        </SettingsRow>
      ))}
    </div>
  );
}

interface Publication {
  publication_id: string;
  agent_id: string;
  name: string;
  revision: number;
}
interface Installation {
  installation_id: string;
  publication_id: string;
  space_name: string;
  revision: number;
  state: string;
}
type Entry = { id: string; label: string; line: string };

async function versions(agentId: string, spaces: boolean, signal: AbortSignal): Promise<Entry[]> {
  const { publications } = await personalRequest<{ publications: Publication[] }>(
    "/personal/publications",
    { signal },
  );
  const own = publications.filter((item) => item.agent_id === agentId);
  if (!spaces)
    return own.map((item) => ({
      id: item.publication_id,
      label: item.name,
      line: "Published version " + item.revision,
    }));
  if (!own.length) return [];
  const ids = new Set(own.map((item) => item.publication_id));
  const { installations } = await personalRequest<{ installations: Installation[] }>(
    "/personal/agent-installations",
    { signal },
  );
  return installations
    .filter((item) => ids.has(item.publication_id))
    .map((item) => ({
      id: item.installation_id,
      label: item.space_name,
      line: "v" + item.revision + ", " + item.state,
    }));
}

export function PublishedVersions({ agent, spaces }: { agent: DirectoryAgent; spaces: boolean }) {
  const [items, setItems] = useState<Entry[]>();
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    setFailed(false);
    void versions(agent.agent_id, spaces, signal).then(
      (rows) => {
        if (!signal.aborted) setItems(rows);
      },
      () => {
        if (!signal.aborted) setFailed(true);
      },
    );
    return () => controller.abort();
  }, [agent.agent_id, spaces, attempt]);
  if (!items)
    return (
      <PaneLoading
        label={spaces ? "Loading Spaces" : "Loading versions"}
        error={failed ? "Couldn’t load agent sharing." : null}
        onRetry={() => setAttempt(attempt + 1)}
      />
    );
  return (
    <>
      {!spaces && (
        <RowGroup>
          <ListRow label={agent.agent_name} description={"Current version " + agent.revision} />
        </RowGroup>
      )}
      {items.length ? (
        <RowGroup>
          {items.map((item) => (
            <ListRow key={item.id} label={item.label} description={item.line} />
          ))}
        </RowGroup>
      ) : (
        <Text wrap tone="muted">
          {spaces
            ? "This agent hasn’t been installed in any Spaces."
            : "No published versions yet."}
        </Text>
      )}
    </>
  );
}

export function AgentMemory({ spaceId }: { spaceId: string }) {
  const memory = useSpaceResource(`/spaces/${encodeURIComponent(spaceId)}/core/memories`, () =>
    hubAPI.listMemories(spaceId),
  );
  if (!memory.data)
    return (
      <PaneLoading
        label="Memory"
        error={memory.error ? "Couldn’t load memory." : null}
        onRetry={() => void memory.reload()}
      />
    );
  if (!memory.data.memories?.length) return <EmptyState title="No memories yet" />;
  return memory.data.memories.map((item) => (
    <div className="flex flex-col gap-1" key={item.id}>
      <Text weight="medium">{item.title}</Text>
      <Text wrap tone="muted">
        {item.content}
      </Text>
    </div>
  ));
}
