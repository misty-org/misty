import { useState } from "react";
import {
  Box,
  AlignLeft,
  Layers,
  Folder,
  Brain,
  Cpu,
  Globe,
  History,
  LockKeyhole,
  Monitor,
  Pencil,
  Plug,
  Sparkles,
  Wrench,
  X,
} from "lucide-react";
import { useSpaceHub } from "@/features/spaces/hub/hub_resources";
import {
  Mark,
  hasMark,
  ConfigurationField,
  ConfigurationGroup,
  ConfigurationLink,
  PaneLoading,
  BackButton,
  Button,
  Field,
  IconButton,
  Input,
  ListRow,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import { AgentFolders } from "@/features/agents";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import {
  changeAccess,
  draftOf,
  engineLabel,
  saveDefinition,
  type AgentDraft,
  type DirectoryAgent,
} from "./agent_directory";
import { AgentMemory, AgentResources, PublishedVersions } from "./AgentResources";

export function DirectoryFace({ engine, large }: { engine: string; large?: boolean }) {
  const mark = "engine:" + engine;
  return <Mark of={hasMark(mark) ? mark : "misty"} size={large ? 40 : 32} />;
}

type Panel =
  | "Profile"
  | "Instructions"
  | "Folders"
  | "Memory"
  | "Skills"
  | "Tools"
  | "Connectors"
  | "Versions"
  | "Spaces"
  | "Access";
type Props = {
  spaceId?: string;
  agent?: DirectoryAgent;
  saving: boolean;
  setSaving(value: boolean): void;
  setDirty(value: boolean): void;
  onDraft(draft?: AgentDraft): void;
  onSaved(agent: DirectoryAgent): void;
  close(): void;
};

export function AgentConfiguration({
  spaceId,
  agent,
  saving,
  setSaving,
  setDirty,
  onDraft,
  onSaved,
  close,
}: Props) {
  const [page, setPage] = useState<Panel | null>(null);
  const [edit, setEdit] = useState<{ revision: number; draft: AgentDraft }>();
  const [access, setAccess] = useState<{ value: "private" | "public"; revision: number }>();
  const shared = agent && "space_id" in agent ? agent : undefined;
  const hub = useSpaceHub(shared?.main ? shared.space_id : "");
  if (shared?.main) {
    if (!hub.data || hub.data.agent_id !== shared.agent_id)
      return (
        <div className="flex flex-col p-4">
          <IconButton className="self-end" label="Close configuration" onClick={close}>
            <X />
          </IconButton>
          <PaneLoading
            inline
            label="Loading configuration"
            error={hub.error || hub.data ? "Couldn’t load the main agent." : null}
            onRetry={() => void hub.reload()}
          />
        </div>
      );
    agent = {
      ...shared,
      agent_name: hub.data.name,
      instructions: hub.data.instructions ?? "",
      skills: hub.data.skills ?? [],
    };
  }
  const editable = !agent || ("space_id" in agent ? agent.can_edit : agent.can_run);
  const blocked = saving || !editable;
  const draft = edit?.draft ?? draftOf(agent);
  const visibility = shared?.visibility ?? (spaceId ? "public" : "private");
  const pending = edit ?? access;
  const stale = pending && pending.revision !== (agent?.revision ?? 0);
  const update = (patch: Partial<AgentDraft>) => {
    const next = { ...draft, ...patch };
    const changed = JSON.stringify(next) !== JSON.stringify(draftOf(agent));
    setEdit(
      changed ? { revision: edit?.revision ?? agent?.revision ?? 0, draft: next } : undefined,
    );
    onDraft(next);
    setDirty(changed);
  };
  function reset() {
    setAccess(undefined);
    setEdit(undefined);
    onDraft(undefined);
    setDirty(false);
    if (agent) setPage(null);
  }
  async function save() {
    if (blocked || stale || !draft.name.trim()) return;
    setSaving(true);
    try {
      const result =
        shared && access
          ? await changeAccess(shared, access.value)
          : await saveDefinition(spaceId, agent, draft);
      onSaved(result);
      reset();
    } catch (error) {
      notify({
        tone: "error",
        message: error instanceof Error ? error.message : "Couldn’t save this agent.",
      });
    } finally {
      setSaving(false);
    }
  }
  const publicAgent = visibility === "public";
  const engines = [...new Set([...OFFERED_ENGINES, draft.engine_id])].map((value) => ({
    value,
    label: engineLabel(value),
    icon: hasMark("engine:" + value) ? <Mark of={"engine:" + value} size={16} /> : undefined,
  }));
  function link(label: Panel, icon: typeof AlignLeft, value?: string | number) {
    return (
      <ConfigurationLink
        label={label}
        icon={icon}
        disabled={saving}
        value={value}
        onOpen={() => setPage(label)}
      />
    );
  }
  const action = (
    <Button
      variant="primary"
      disabled={blocked || !!stale || !draft.name.trim()}
      onClick={() => void save()}
    >
      {agent ? "Save" : "Create"}
    </Button>
  );
  return (
    <section aria-label="Configuration" className="flex min-h-0 flex-1 flex-col">
      <div
        key={page ?? "overview"}
        className="flex min-h-0 flex-1 flex-col overflow-y-auto px-5 pb-4"
      >
        <div className="flex min-w-0 shrink-0 items-center gap-2 py-4">
          {page ? (
            <>
              <BackButton disabled={saving} onClick={() => (access ? reset() : setPage(null))} />
              <Text className="flex-1" size="page" weight="semibold">
                {page}
              </Text>
              {!agent && (
                <Button variant="secondary" onClick={() => setPage(null)}>
                  Done
                </Button>
              )}
            </>
          ) : (
            <>
              <DirectoryFace engine={draft.engine_id} large />
              <div className="ml-1 flex min-w-0 flex-1 flex-col">
                {agent ? (
                  <>
                    <Text size="page" weight="semibold">
                      {draft.name.trim() || agent.agent_name}
                    </Text>
                    <Text tone="muted" size="meta">
                      {draft.description || shared?.owner_name || "Version " + agent.revision}
                    </Text>
                  </>
                ) : (
                  <>
                    <Input
                      variant="title"
                      placeholder="Agent name"
                      aria-label="Name"
                      autoFocus
                      required
                      disabled={saving}
                      maxLength={80}
                      value={draft.name}
                      onChange={(event) => update({ name: event.target.value })}
                      onKeyDown={(event) => {
                        if (event.key === "Enter" && !event.nativeEvent.isComposing) void save();
                      }}
                    />
                    {spaceId ? (
                      <Input
                        variant="title"
                        className="text-meta font-normal"
                        placeholder="Description"
                        aria-label="Description"
                        disabled={saving}
                        maxLength={2000}
                        value={draft.description}
                        onChange={(event) => update({ description: event.target.value })}
                      />
                    ) : (
                      <Text tone="muted" size="meta">
                        Personal agent
                      </Text>
                    )}
                  </>
                )}
              </div>
              {agent
                ? editable && (
                    <IconButton label="Edit" disabled={saving} onClick={() => setPage("Profile")}>
                      <Pencil />
                    </IconButton>
                  )
                : action}
            </>
          )}
          <IconButton label="Close configuration" disabled={saving} onClick={close}>
            <X />
          </IconButton>
        </div>
        {!page && (
          <>
            <ConfigurationGroup>
              {spaceId && editable ? (
                <ConfigurationField
                  label="Engine"
                  icon={Cpu}
                  disabled={saving}
                  options={engines}
                  value={draft.engine_id}
                  onValueChange={(engine_id) => update({ engine_id })}
                />
              ) : (
                <ConfigurationField
                  label="Engine"
                  icon={Cpu}
                  mark={<Mark of={"engine:" + draft.engine_id} size={16} />}
                  value={engineLabel(draft.engine_id)}
                />
              )}
              <ConfigurationField
                label="Model"
                icon={Box}
                value={shared?.engine_model || "Default"}
                mark={
                  shared?.engine_model && hasMark("engine:" + draft.engine_id) ? (
                    <Mark of={"engine:" + draft.engine_id} size={16} />
                  ) : undefined
                }
              />
              <ConfigurationField
                label="Device"
                icon={Monitor}
                value={spaceId ? "Channel" : "Automatic"}
              />
              {shared && editable ? (
                <ConfigurationField
                  label="Access"
                  icon={publicAgent ? Globe : LockKeyhole}
                  value={visibility}
                  disabled={saving || !!edit}
                  options={[
                    { label: "Private", value: "private" },
                    { label: "Public", value: "public" },
                  ]}
                  onValueChange={(value) => {
                    if (value === visibility) return;
                    setAccess({
                      value: value === "private" ? "private" : "public",
                      revision: shared.revision,
                    });
                    setDirty(true);
                    setPage("Access");
                  }}
                />
              ) : (
                <ConfigurationField
                  label="Access"
                  icon={publicAgent ? Globe : LockKeyhole}
                  value={publicAgent ? "Public" : "Private"}
                />
              )}
            </ConfigurationGroup>
            <ConfigurationGroup>
              {link("Instructions", AlignLeft)}
              {link("Skills", Sparkles, spaceId ? draft.skills.length : undefined)}
              {link("Tools", Wrench, spaceId ? draft.mcp_servers.length : undefined)}
              {link("Connectors", Plug, spaceId ? draft.connectors.length : undefined)}
              {agent && link("Folders", Folder)}
              {shared?.main && link("Memory", Brain)}
            </ConfigurationGroup>
            {agent && (
              <ConfigurationGroup>
                {link("Versions", History, "v" + agent.revision)}
                {link("Spaces", Layers, shared?.space_name)}
              </ConfigurationGroup>
            )}
          </>
        )}
        {page && (
          <div className="flex flex-col gap-4">
            {page === "Profile" && (
              <>
                <Field label="Name">
                  <Input
                    maxLength={80}
                    required
                    disabled={blocked}
                    value={draft.name}
                    onChange={(event) => update({ name: event.target.value })}
                  />
                </Field>
                {spaceId && (
                  <Field label="Description">
                    <Textarea
                      rows={3}
                      maxLength={2000}
                      disabled={blocked}
                      value={draft.description}
                      onChange={(event) => update({ description: event.target.value })}
                    />
                  </Field>
                )}
              </>
            )}
            {page === "Instructions" && (
              <Textarea
                aria-label="Instructions"
                rows={12}
                readOnly={blocked}
                maxLength={100000}
                placeholder="How should this agent work?"
                value={draft.instructions}
                onChange={(event) => update({ instructions: event.target.value })}
              />
            )}
            {page === "Access" && shared && (
              <Text wrap>
                {access?.value === "public"
                  ? "Everyone in " +
                    shared.space_name +
                    " will be able to see this agent and its instructions."
                  : "Only you will see this agent. Agents in shared channels must remain public."}
              </Text>
            )}
            {(page === "Skills" || page === "Tools" || page === "Connectors") && (
              <AgentResources
                preview={!spaceId}
                page={page}
                draft={draft}
                disabled={blocked}
                update={update}
              />
            )}
            {agent && page === "Folders" && (
              <AgentFolders agentId={agent.agent_id} editable={editable} />
            )}
            {shared?.main && page === "Memory" && <AgentMemory spaceId={shared.space_id} />}
            {agent &&
              (page === "Versions" || page === "Spaces") &&
              (shared ? (
                page === "Versions" ? (
                  <ListRow
                    label={shared.agent_name}
                    description={"Current · v" + shared.revision}
                  />
                ) : (
                  <ListRow
                    label={shared.space_name}
                    description={publicAgent ? "Public" : "Private"}
                  />
                )
              ) : (
                <PublishedVersions agent={agent} spaces={page === "Spaces"} />
              ))}
          </div>
        )}
      </div>
      {agent && (edit || access) && (
        <div className="flex flex-none flex-col gap-2 p-4 pt-2">
          {stale ? (
            <Text wrap tone="muted">
              This agent changed elsewhere. Cancel to load the latest version.
            </Text>
          ) : (
            agent &&
            !shared && (
              <Text wrap tone="muted" size="meta">
                Saving stops any active run for this agent.
              </Text>
            )
          )}
          <div className="flex items-center justify-end gap-2">
            <Button variant="secondary" disabled={saving} onClick={reset}>
              Cancel
            </Button>
            {action}
          </div>
        </div>
      )}
    </section>
  );
}
