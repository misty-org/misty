import { useEffect, useMemo, useState, type ComponentProps } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  ArrowDownAZ,
  ArrowDownWideNarrow,
  CalendarClock,
  Download,
  Eye,
  Pencil,
  Trash2,
} from "lucide-react";
import {
  Button,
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
import { useProjectStarts } from "@/features/agents";
import { FileNameIcon } from "@/features/files";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import { opensInDocs, spaceDocsPath } from "@/features/spaces/docs/docs_route";
import { ArtifactDetails } from "./ArtifactDetails";
import { useArtifactNames } from "./use_artifact_names";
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

export function ArtifactsPage({
  spaceId,
  projectId,
  start,
  docsOnly,
}: {
  spaceId: string;
  projectId?: string;
  start?: ComponentProps<typeof FramedPage>["start"];
  docsOnly?: boolean;
}) {
  const location = useLocation();
  const navigate = useNavigate();
  const asked = new URLSearchParams(location.search).get("artifact") ?? "";
  const everyArtifact = useSpaceArtifacts(spaceId);
  const { loaded, error, retry } = everyArtifact;
  const artifacts = useMemo(() => {
    const inProject = projectId
      ? everyArtifact.artifacts.filter((item) => item.project_id === projectId)
      : everyArtifact.artifacts;
    return docsOnly ? inProject.filter(opensInDocs) : inProject;
  }, [everyArtifact.artifacts, projectId, docsOnly]);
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
  const [making, setMaking] = useState(false);

  const newDocument = async () => {
    setMaking(true);
    try {
      const taken = new Set(
        everyArtifact.artifacts.map((artifact) => artifact.name.toLocaleLowerCase()),
      );
      let name = "Untitled document.md";
      for (let n = 2; taken.has(name.toLocaleLowerCase()); n += 1)
        name = `Untitled document ${n}.md`;
      /* A Project's documents are live: the room belongs to a Project. */
      const home =
        projectId ??
        (await tasksAPI.projects(spaceId).catch(() => ({ projects: [] }))).projects[0]?.id;
      const made = await artifactsAPI.create(
        spaceId,
        name,
        new Blob(["\n"], { type: "text/markdown" }),
        {
          mime: "text/markdown",
          ...(home ? { project_id: home } : {}),
        },
      );
      announceArtifact(made);
      navigate(spaceDocsPath(spaceId, made.id));
    } catch (cause) {
      notify({ message: failureText(cause, "The document couldn't be made."), tone: "error" });
    } finally {
      setMaking(false);
    }
  };

  const agentOptions = [...new Set(artifacts.map((artifact) => artifact.agent_id).filter(Boolean))];
  const projectOptions = [
    ...new Set(artifacts.map((artifact) => artifact.project_id).filter(Boolean)),
  ];

  const download = (artifact: Artifact) =>
    void artifactsAPI.download(spaceId, artifact).catch((cause: unknown) =>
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
              <MenuItem
                icon={Trash2}
                label="Delete"
                danger
                onSelect={() => void remove(artifact)}
              />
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
        title="The library couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    ) : (
      <PaneLoading label="Loading the library" />
    )
  ) : !artifacts.length ? (
    <EmptyState
      title="Make your first thing"
      starters={[
        {
          label: "Ask an agent to make something",
          icon: spaceIcons.chat,
          onClick: () => starts.ask("Make "),
        },
        { label: "Write a document", icon: spaceIcons.docs, onClick: () => void newDocument() },
        { label: "Make an agent", icon: spaceIcons.agents, onClick: starts.makeAgent },
      ]}
    />
  ) : !items.length ? (
    <EmptyState title="No items match" line="Try another search or filter." />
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
      start={start}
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
                  onOpenDocs={(opened) => navigate(spaceDocsPath(spaceId, opened.id))}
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
              <Button variant="primary" disabled={making} onClick={() => void newDocument()}>
                New document
              </Button>
              <ToolbarDivider />
              <CollectionSearch
                aria-label="Search the library"
                placeholder="Search the library"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                onClear={() => setQuery("")}
              />
              <CollectionFilterMenu
                label="Filter the library"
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
