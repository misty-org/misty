import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  Button,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  FieldError,
  FramedPage,
  InlineLink,
  ListRow,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  Separator,
  Text,
  Textarea,
  useConfirmDelete,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { projectNames } from "@/features/agents/personal/project_names";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import {
  foldersOf,
  memorySaveError,
  memoryTitle,
  projectMemoryAPI,
  startMemory,
  type ProjectMemoryFile,
  type ProjectMemoryPlace,
} from "./project_memory_api";

type Branch = { key: string; label: string; agent?: AgentProfile; place?: ProjectMemoryPlace };
type Failed = { error: string };
type Listed = ProjectMemoryFile[] | Failed;
type Item = { key: string; branch: Branch; group: string; file: ProjectMemoryFile };
type Group = { key: string; label: string; items: Item[] };

const savedAt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

const fileKey = (branch: string, file: ProjectMemoryFile) =>
  `${branch}/${file.person}/${file.slot}`;
const failure = (reason: unknown): Failed => ({
  error: reason instanceof Error ? reason.message : String(reason),
});

function when(at: string) {
  const date = new Date(at);
  return Number.isNaN(date.getTime()) ? "" : savedAt.format(date);
}

export function ProjectMemory({
  spaceId,
  projectId,
  name,
  focus,
}: {
  spaceId: string;
  projectId?: string;
  name?: string;
  mark?: ReactNode;
  focus?: AgentProfile;
}) {
  const agents = usePersonalAgentsStore((state) => state.agents);
  const [fetchedName, setFetchedName] = useState("");
  const projectName = name || fetchedName || "Project";
  const branches = useMemo<Branch[]>(() => {
    const inProject = projectId
      ? agents.filter((agent) => agent.project_id === projectId && !agent.system_managed)
      : [];
    const shown =
      focus && !inProject.some((agent) => agent.id === focus.id)
        ? [...inProject, focus]
        : inProject;
    return [
      ...(projectId ? [{ key: "project", label: projectName, place: { projectId } }] : []),
      ...shown.map((agent) => ({
        key: agent.id,
        label: agent.name,
        agent,
        place:
          projectId && inProject.includes(agent) ? { projectId, agentId: agent.id } : undefined,
      })),
    ];
  }, [agents, projectId, projectName, focus]);
  const placesKey = branches
    .filter((branch) => branch.place)
    .map((branch) => branch.key)
    .join("|");

  const [listed, setListed] = useState<Record<string, Listed>>({});
  const [openKey, setOpenKey] = useState<string>();
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const confirm = useConfirmDelete();

  useEffect(() => {
    const lookup = projectNames.maybe();
    if (name || !projectId || !spaceId || !lookup) return;
    let live = true;
    void lookup(spaceId, projectId).then(
      (found) => live && setFetchedName(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [name, spaceId, projectId]);

  useEffect(() => {
    if (!projectId || !placesKey) return;
    let live = true;
    for (const key of placesKey.split("|")) {
      const place = key === "project" ? { projectId } : { projectId, agentId: key };
      void projectMemoryAPI
        .list(place)
        .then(async (files) =>
          files.length || !(await startMemory(place)) ? files : projectMemoryAPI.list(place),
        )
        .then(
          (files) => live && setListed((current) => ({ ...current, [key]: files })),
          (reason: unknown) =>
            live && setListed((current) => ({ ...current, [key]: failure(reason) })),
        );
    }
    return () => {
      live = false;
    };
  }, [placesKey, projectId]);

  const filesOf = (branch: Branch) => {
    const found = listed[branch.key];
    return Array.isArray(found) ? found : [];
  };
  const loaded = branches.every((branch) => !branch.place || listed[branch.key]);
  const groups: Group[] = branches.flatMap((branch) => {
    if (branch.key === "project") {
      const label = `${branch.label}, shared with everyone`;
      const items = filesOf(branch).map((file) => ({
        key: fileKey(branch.key, file),
        branch,
        group: label,
        file,
      }));
      return items.length ? [{ key: branch.key, label, items }] : [];
    }
    return foldersOf(filesOf(branch)).map((folder) => {
      const label = `${branch.label} and ${folder.name}`;
      return {
        key: `${branch.key}/${folder.person}`,
        label,
        items: folder.files.map((file) => ({
          key: fileKey(branch.key, file),
          branch,
          group: label,
          file,
        })),
      };
    });
  });
  const items = groups.flatMap((group) => group.items);
  const first = (focus && items.find((item) => item.branch.key === focus.id)) || items[0];
  const open = items.find((item) => item.key === openKey) ?? (loaded ? first : undefined);
  const failures = branches.flatMap((branch) => {
    const found = listed[branch.key];
    return found && !Array.isArray(found) ? [`${branch.label}: ${found.error}`] : [];
  });

  const replace = (branch: Branch, change: (files: ProjectMemoryFile[]) => ProjectMemoryFile[]) =>
    setListed((current) => ({ ...current, [branch.key]: change(filesOf(branch)) }));

  const pick = (key: string) => {
    setOpenKey(key);
    setEditing(null);
    setError("");
  };

  const save = async () => {
    if (!open?.branch.place) return;
    setBusy(true);
    setError("");
    try {
      const saved = await projectMemoryAPI.save(open.branch.place, open.file, draft);
      replace(open.branch, (files) =>
        files.map((each) =>
          each.person === saved.person && each.slot === saved.slot ? { ...each, ...saved } : each,
        ),
      );
      setEditing(null);
    } catch (reason) {
      setError(memorySaveError(reason));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    const item = open;
    if (!item?.branch.place) return;
    const place = item.branch.place;
    await confirm.confirm({
      title: `Delete "${memoryTitle(item.file)}"?`,
      what: "Every agent in the Project forgets it. This can't be undone.",
      onConfirm: async () => {
        await projectMemoryAPI.remove(place, item.file);
        replace(item.branch, (files) =>
          files.filter((each) => !(each.person === item.file.person && each.slot === item.file.slot)),
        );
        setOpenKey(undefined);
      },
    });
  };

  const saver = focus?.name ?? "Each agent";
  const topics = loaded ? (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto p-3">
        <RowGroupStack>
          {groups.map((group) => (
            <RowGroupSection key={group.key} title={group.label}>
              {group.items.map((item) => (
                <ListRow
                  key={item.key}
                  label={memoryTitle(item.file)}
                  selected={open?.key === item.key}
                  onOpen={() => pick(item.key)}
                />
              ))}
            </RowGroupSection>
          ))}
        </RowGroupStack>
        <FieldError message={failures.join(" ")} />
      </div>
      <Separator />
      <Text as="p" size="meta" tone="muted" wrap className="m-0 p-3">
        {`${saver} saves memory by itself. `}
        {focus ? (
          <InlineLink onClick={() => requestAgentSettings(focus.id)}>
            Change in its settings
          </InlineLink>
        ) : null}
      </Text>
    </div>
  ) : (
    <PaneLoading label="Loading memory" />
  );

  return (
    <DialogContent size="xl" tone="page" layout="scroll" aria-describedby={undefined}>
      <DialogHeader>
        <DialogTitle>Memory</DialogTitle>
      </DialogHeader>
      <DialogBody>
        <FramedPage
          autoSaveId="project-memory"
          className="h-144"
          start={{
            id: "topics",
            label: "Resize the topics",
            width: 300,
            minWidth: 216,
            keep: true,
            content: topics,
          }}
        >
          {open ? (
            <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-6">
              <div className="grid gap-1">
                <Text as="h2" size="title" weight="semibold" tone="bright">
                  {memoryTitle(open.file)}
                </Text>
                <Text size="meta" tone="muted">
                  {[
                    open.group,
                    `saved by ${open.file.person_name || "someone"}`,
                    when(open.file.updated_at),
                  ]
                    .filter(Boolean)
                    .join(", ")}
                </Text>
              </div>
              {editing === open.key ? (
                <>
                  <Textarea
                    aria-label={memoryTitle(open.file)}
                    className="min-h-60 flex-1 resize-none"
                    value={draft}
                    onChange={(event) => setDraft(event.target.value)}
                  />
                  <FieldError message={error} />
                  <div className="flex justify-end gap-2">
                    <Button variant="quiet" disabled={busy} onClick={() => setEditing(null)}>
                      Cancel
                    </Button>
                    <Button
                      variant="primary"
                      disabled={busy || !draft.trim() || draft === open.file.content}
                      onClick={() => void save()}
                    >
                      Save
                    </Button>
                  </div>
                </>
              ) : (
                <>
                  {open.branch.place ? (
                    <div className="flex gap-2">
                      <Button
                        size="sm"
                        onClick={() => {
                          setDraft(open.file.content);
                          setEditing(open.key);
                          setError("");
                        }}
                      >
                        Edit
                      </Button>
                      <Button size="sm" onClick={() => void remove()}>
                        Delete
                      </Button>
                    </div>
                  ) : null}
                  <Text as="div" bare tone="default">
                    <MistyMarkdown size="body">{open.file.content}</MistyMarkdown>
                  </Text>
                </>
              )}
            </div>
          ) : loaded ? (
            <EmptyState title="Nothing saved yet" />
          ) : null}
        </FramedPage>
        {confirm.dialog}
      </DialogBody>
    </DialogContent>
  );
}
