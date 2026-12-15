import { useEffect, useState } from "react";
import { Globe, LockKeyhole, Plus } from "lucide-react";
import {
  Button,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  Pressable,
  PaneLoading,
  SearchField,
  Text,
  spaceIcons,
  useConfirmDelete,
  useTouch,
} from "@misty/ui";
import { AgentConfiguration, DirectoryFace } from "./AgentConfiguration";
import {
  engineLabel,
  useAgentDirectory,
  type AgentDraft,
  type DirectoryAgent,
} from "./agent_directory";

function DirectoryRow({
  agent,
  draft,
  spaceId,
  selected,
  onOpen,
}: {
  agent?: DirectoryAgent;
  draft?: AgentDraft;
  spaceId?: string;
  selected: boolean;
  onOpen(): void;
}) {
  const shared = agent && "space_id" in agent ? agent : undefined;
  const isPublic = shared ? shared.visibility === "public" : !!spaceId;
  const Icon = isPublic ? Globe : LockKeyhole;
  const name = draft?.name.trim() || agent?.agent_name || "New agent";
  const subtitle =
    draft?.description?.trim() ||
    shared?.description ||
    shared?.owner_name ||
    (agent ? "Version " + agent.revision : "Draft");
  const engine = draft?.engine_id ?? agent?.engine_id ?? "claude";
  return (
    <Pressable
      wash="row"
      selected={selected}
      onClick={onOpen}
      className="flex w-full items-center gap-3 rounded-lg p-2.5"
    >
      <DirectoryFace engine={engine} />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <Text size="control" weight="semibold">
          {name}
        </Text>
        <Text size="meta" tone="muted">
          {subtitle}
        </Text>
      </div>
      <Text size="meta" tone="muted" className="max-w-1/3">
        {engineLabel(engine)}
      </Text>
      <Icon
        className="size-3.5 shrink-0 text-cream-muted"
        role="img"
        aria-label={isPublic ? "Public" : "Private"}
      />
    </Pressable>
  );
}

export function AgentWorkspace({
  spaceId,
  initialAgent,
  canCreate = !spaceId,
}: {
  spaceId?: string;
  initialAgent?: string | null;
  canCreate?: boolean;
}) {
  const { agents, failed, reload, saved } = useAgentDirectory(spaceId);
  const touch = useTouch();
  const [selected, setSelected] = useState<string | null | undefined>(
    initialAgent || (touch ? "" : null),
  );
  const [query, setQuery] = useState("");
  const [draft, setDraft] = useState<AgentDraft>();
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const creating = selected === undefined && canCreate;
  const current =
    selected === null ? agents?.[0] : agents?.find((agent) => agent.agent_id === selected);
  useEffect(() => {
    if (current && selected === null) setSelected(current.agent_id);
  }, [current, selected]);
  const search = query.trim().toLowerCase();
  const results = agents?.filter((agent) =>
    [
      agent.agent_name,
      engineLabel(agent.engine_id),
      ...("space_id" in agent
        ? [agent.owner_name, agent.description, agent.engine_model, agent.visibility]
        : ["Private"]),
    ].some((value) => value.toLowerCase().includes(search)),
  );
  function select(id: string | undefined) {
    if (saving || id === selected) return;
    const apply = () => {
      setDirty(false);
      setDraft(undefined);
      setSelected(id);
    };
    if (!dirty) return apply();
    void confirm({
      title: "Discard changes?",
      what: "Your edits to this agent will be lost.",
      confirmLabel: "Discard",
      onConfirm: async () => apply(),
    });
  }
  return (
    <FramedPage
      autoSaveId="agent-directory"
      workMinWidth={260}
      toolbar={
        <FramedBar
          start={
            <Text weight="semibold" size="page">
              Agents
            </Text>
          }
        >
          {canCreate && !creating && (
            <Button
              variant="primary"
              disabled={!agents || saving}
              onClick={() => select(undefined)}
            >
              <Plus />
              New
            </Button>
          )}
        </FramedBar>
      }
      end={
        current || creating
          ? {
              id: "configuration",
              label: "Resize configuration",
              width: 570,
              defaultFraction: 0.55,
              minWidth: 292,
              maxWidth: 800,
              narrow: "cover",
              touch: "push",
              onClose: () => select(""),
              content: (
                <AgentConfiguration
                  key={current ? "agent:" + current.agent_id : "new"}
                  agent={current}
                  spaceId={spaceId}
                  saving={saving}
                  setSaving={setSaving}
                  setDirty={setDirty}
                  onDraft={setDraft}
                  close={() => select("")}
                  onSaved={(agent) => {
                    saved(agent);
                    setDraft(undefined);
                    setDirty(false);
                    setSelected(agent.agent_id);
                    if (creating) setQuery("");
                  }}
                />
              ),
            }
          : null
      }
    >
      {dialog}
      {failed ? (
        <ErrorState title="Couldn’t load agents" action={{ label: "Retry", onClick: reload }} />
      ) : !agents ? (
        <PaneLoading label="Loading agents" />
      ) : !agents.length && !creating ? (
        <EmptyState icon={spaceIcons.agents} title="No agents yet" />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-3 px-2.5 py-3.5">
          <SearchField
            aria-label="Search agents"
            placeholder="Search"
            containerClassName="mx-1 shrink-0"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
          <div className="min-h-0 flex-1 overflow-y-auto">
            {creating && (
              <DirectoryRow
                draft={draft}
                spaceId={spaceId}
                selected
                onOpen={() => select(undefined)}
              />
            )}
            {!results?.length && !creating && <EmptyState title="No matching agents" />}
            {results?.map((agent) => (
              <DirectoryRow
                key={agent.agent_id}
                agent={agent}
                draft={dirty && current?.agent_id === agent.agent_id ? draft : undefined}
                selected={current?.agent_id === agent.agent_id}
                onOpen={() => select(agent.agent_id)}
              />
            ))}
          </div>
        </div>
      )}
    </FramedPage>
  );
}
