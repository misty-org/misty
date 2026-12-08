import { useEffect, useMemo, useState } from "react";
import { useLocation } from "react-router-dom";
import {
  ArrowDownAZ,
  ArrowDownWideNarrow,
  CalendarClock,
  Download,
  Eye,
  LayoutGrid,
  Pencil,
  Trash2,
} from "lucide-react";
import {
  CollectionFilterMenu,
  CollectionHeading,
  CollectionItems,
  CollectionPage,
  CollectionSearch,
  CollectionSortMenu,
  type CollectionSortDirection,
  CollectionViewToggle,
  EmptyState,
  ErrorState,
  FramedPage,
  PaneLoading,
  MenuItem,
  MenuSeparator,
  notify,
  RenameItemDialog,
  spaceIcons,
  ToolbarDivider,
  useCollectionView,
  useConfirmDelete,
  type CollectionItem,
} from "@misty/ui";
import { spaceAgentsAPI, useProjectStarts } from "@/features/agents";
import { requestOpenExplore } from "@/shared/lib/open_explore";
import { FileNameIcon } from "@/features/files";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import { ArtifactDetails, type ArtifactNames } from "./ArtifactDetails";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, announceArtifactDeleted } from "./artifact_events";
import {
  artifactKind,
  artifactKindNames,
  artifactVersionsText,
  formatArtifactBytes,
  formatArtifactDate,
} from "./artifact_kinds";
import type { Artifact } from "./artifact_types";
import { useArtifactManage } from "./artifact_access";
import { useArtifactThumbs } from "./use_artifact_content";
import { useSpaceArtifacts } from "./use_space_artifacts";

type SortOrder = "updated" | "name" | "size";

const sortOptions = [
  {
    value: "updated",
    label: "Last updated",
    icon: CalendarClock,
    directions: ["Newest first", "Oldest first"],
  },
  { value: "name", label: "Name", icon: ArrowDownAZ, directions: ["A to Z", "Z to A"] },
  {
    value: "size",
    label: "Size",
    icon: ArrowDownWideNarrow,
    directions: ["Largest first", "Smallest first"],
  },
] as const;

const ALL = "all";

const failureText = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message ? cause.message : fallback;

function useSpaceNames(spaceId: string) {
  const [agents, setAgents] = useState<Map<string, string>>(() => new Map());
  const [projects, setProjects] = useState<Map<string, string>>(() => new Map());
  useEffect(() => {
    let live = true;
    void spaceAgentsAPI.list(spaceId).then(
      (answer) => {
        if (live) setAgents(new Map(answer.agents.map((each) => [each.agent_id, each.agent_name])));
      },
      () => undefined,
    );
    void tasksAPI.projects(spaceId).then(
      (answer) => {
        if (live) setProjects(new Map(answer.projects.map((each) => [each.id, each.name])));
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [spaceId]);
  return { agents, projects };
}

function useArtifactNames(spaceId: string): ArtifactNames {
  const { agents: agentNames, projects: projectNames } = useSpaceNames(spaceId);
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  useEffect(() => {
    if (!members)
      void useSpacesStore
        .getState()
        .loadMembers(spaceId)
        .catch(() => undefined);
  }, [members, spaceId]);
  return {
    agent: (id) => agentNames.get(id) ?? "",
    project: (id) => projectNames.get(id) ?? "",
    member: (id) => members?.find((member) => member.user_id === id)?.name ?? "",
  };
}

export function ArtifactVersionPanel({
  spaceId,
  artifactId,
  version,
  onClose,
}: {
  spaceId: string;
  artifactId: string;
  version: number;
  onClose(): void;
}) {
  const { artifacts, loaded, error, retry } = useSpaceArtifacts(spaceId);
  const names = useArtifactNames(spaceId);
  const manages = useArtifactManage(spaceId);
  const artifact = artifacts.find((item) => item.id === artifactId);
  if (artifact)
    return (
      <ArtifactDetails
        key={`${artifact.id}:${version}`}
        artifact={artifact}
        names={names}
        manages={manages(artifact)}
        version={version}
        onClose={onClose}
      />
    );
  if (!loaded && !error) return <PaneLoading label="Opening the artifact" />;
  return (
    <ErrorState
      title="The artifact couldn't open"
      line={error || "It isn't among this Project's artifacts."}
      action={{ label: "Try again", variant: "secondary", onClick: retry }}
    />
  );
}

function sorted(
  artifacts: Artifact[],
  order: SortOrder,
  direction: CollectionSortDirection,
): Artifact[] {
  const list = [...artifacts];
  if (order === "name")
    list.sort((a, b) =>
      a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" }),
    );
  else if (order === "size") list.sort((a, b) => b.size - a.size);
  else list.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  return direction === "desc" ? list.reverse() : list;
}

export function ArtifactsPage({ spaceId, projectId }: { spaceId: string; projectId?: string }) {
  const location = useLocation();
  const asked = new URLSearchParams(location.search).get("artifact") ?? "";
  const everyArtifact = useSpaceArtifacts(spaceId);
  const { loaded, error, retry } = everyArtifact;
  const artifacts = useMemo(
    () =>
      projectId
        ? everyArtifact.artifacts.filter((item) => item.project_id === projectId)
        : everyArtifact.artifacts,
    [everyArtifact.artifacts, projectId],
  );
  const starts = useProjectStarts(spaceId, projectId ?? "");
  const [selectedId, setSelectedId] = useState(asked);
  const [query, setQuery] = useState("");
  const [agent, setAgent] = useState(ALL);
  const [project, setProject] = useState(ALL);
  const [order, setOrder] = useState<SortOrder>("updated");
  const [direction, setDirection] = useState<CollectionSortDirection>("asc");
  const [view, setView] = useCollectionView("space-artifacts", "grid");
  const [renaming, setRenaming] = useState<Artifact | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const manages = useArtifactManage(spaceId);

  useEffect(() => {
    if (asked) setSelectedId(asked);
  }, [asked]);

  const names = useArtifactNames(spaceId);

  const thumbs = useArtifactThumbs(artifacts);
  const needle = query.trim().toLocaleLowerCase();
  const shown = useMemo(
    () =>
      sorted(
        artifacts.filter(
          (artifact) =>
            (agent === ALL || artifact.agent_id === agent) &&
            (project === ALL || artifact.project_id === project) &&
            (!needle || artifact.name.toLocaleLowerCase().includes(needle)),
        ),
        order,
        direction,
      ),
    [artifacts, agent, project, needle, order, direction],
  );
  const selected = artifacts.find((artifact) => artifact.id === selectedId) ?? null;

  const agentOptions = [...new Set(artifacts.map((artifact) => artifact.agent_id).filter(Boolean))];
  const projectOptions = [
    ...new Set(artifacts.map((artifact) => artifact.project_id).filter(Boolean)),
  ];

  const download = (artifact: Artifact) =>
    void artifactsAPI
      .download(spaceId, artifact)
      .catch((cause: unknown) =>
        notify({
          message: failureText(cause, `${artifact.name} couldn't be downloaded.`),
          tone: "error",
        }),
      );

  const remove = async (artifact: Artifact) => {
    const done = await confirm({
      title: `Delete "${artifact.name}"?`,
      what: "It and all its versions are deleted for everyone in this Space. This can't be undone.",
      onConfirm: () => artifactsAPI.remove(spaceId, artifact.id),
    });
    if (!done) return;
    if (selectedId === artifact.id) setSelectedId("");
    announceArtifactDeleted(spaceId, artifact.id);
  };

  const madeBy = (artifact: Artifact) =>
    artifact.agent_id ? names.agent(artifact.agent_id) : names.member(artifact.created_by);

  const items: CollectionItem[] = shown.map((artifact) => {
    const thumb = thumbs[artifact.id];
    return {
      id: artifact.id,
      title: artifact.name,
      icon: <FileNameIcon name={artifact.name} />,
      preview: thumb ? <img src={thumb} alt="" draggable={false} /> : undefined,
      category: artifactKindNames[artifactKind(artifact)],
      updated: formatArtifactDate(artifact.updated_at),
      updatedAt: artifact.updated_at,
      creator: madeBy(artifact) || "Someone in this Space",
      metadata: {
        Size: formatArtifactBytes(artifact.size),
        Versions: artifactVersionsText(artifact.version_count),
        Project: artifact.project_id ? names.project(artifact.project_id) || "—" : "—",
      },
      sortValues: { Size: artifact.size, Versions: artifact.version_count },
      menuLabel: `Actions for ${artifact.name}`,
      menu: () => (
        <>
          <MenuItem icon={Eye} label="Details" onSelect={() => setSelectedId(artifact.id)} />
          <MenuItem icon={Download} label="Download" onSelect={() => download(artifact)} />
          <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(artifact)} />
          {manages(artifact) ? (
            <>
              <MenuSeparator />
              <MenuItem icon={Trash2} label="Delete" danger onSelect={() => void remove(artifact)} />
            </>
          ) : null}
        </>
      ),
      onOpen: () => setSelectedId(artifact.id),
    };
  });

  const filtered = agent !== ALL || project !== ALL;
  const body = !loaded ? (
    error ? (
      <ErrorState
        title="The artifacts couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    ) : (
      <PaneLoading label="Loading artifacts" />
    )
  ) : !artifacts.length ? (
    <EmptyState
      title="Make your first artifact"
      starters={[
        {
          label: "Ask an agent to make something",
          icon: spaceIcons.chat,
          onClick: () => starts.ask("Make "),
        },
        {
          label: "Get an app that makes files",
          icon: LayoutGrid,
          onClick: () => requestOpenExplore("apps"),
        },
        { label: "Make an agent", icon: spaceIcons.agents, onClick: starts.makeAgent },
      ]}
    />
  ) : !items.length ? (
    <EmptyState title="No artifacts match" line="Try another search or filter." />
  ) : (
    <CollectionItems
      view={view}
      items={items}
      columnSetId="space-artifacts"
      remember="space-artifacts"
      categoryLabel="Kind"
      creatorLabel="Made by"
      fields={["Size", "Versions", "Project"]}
      showLastActivity
      selectedIds={selected ? [selected.id] : []}
    />
  );

  return (
    <FramedPage
      autoSaveId="space-artifacts"
      end={
        selected
          ? {
              id: "artifact",
              label: "Resize the artifact's details",
              width: 360,
              minWidth: 288,
              maxWidth: 560,
              narrow: "cover",
              content: (
                <ArtifactDetails
                  key={selected.id}
                  artifact={selected}
                  names={names}
                  manages={manages(selected)}
                  onClose={() => setSelectedId("")}
                />
              ),
            }
          : null
      }
    >
      <CollectionPage>
        <CollectionHeading
          end={
            <>
              <CollectionSearch
                aria-label="Search artifacts"
                placeholder="Search artifacts"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onClear={() => setQuery("")}
              />
              <CollectionFilterMenu
                label="Filter artifacts"
                active={filtered}
                onReset={() => {
                  setAgent(ALL);
                  setProject(ALL);
                }}
                groups={[
                  {
                    label: "Agent",
                    value: agent,
                    defaultValue: ALL,
                    onChange: setAgent,
                    options: [
                      { value: ALL, label: "Every agent" },
                      ...agentOptions.map((id) => ({
                        value: id,
                        label: names.agent(id) || "An agent",
                      })),
                    ],
                  },
                  {
                    label: "Project",
                    value: project,
                    defaultValue: ALL,
                    onChange: setProject,
                    options: [
                      { value: ALL, label: "Every project" },
                      ...projectOptions.map((id) => ({
                        value: id,
                        label: names.project(id) || "A project",
                      })),
                    ],
                  },
                ]}
              />
              <CollectionSortMenu
                value={order}
                options={sortOptions}
                onChange={(next) => {
                  setOrder(next);
                  setDirection("asc");
                }}
                direction={direction}
                onDirectionChange={setDirection}
              />
              <ToolbarDivider />
              <CollectionViewToggle value={view} onChange={setView} />
            </>
          }
        />
        {body}
      </CollectionPage>
      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title="Rename artifact"
          initialName={renaming.name}
          onConfirm={async (name) => {
            announceArtifact(await artifactsAPI.rename(spaceId, renaming.id, name));
          }}
          onClose={() => setRenaming(null)}
        />
      ) : null}
      {dialog}
      {starts.dialog}
    </FramedPage>
  );
}
