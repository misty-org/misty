import { useEffect, useMemo, useState, type ComponentProps, type ReactNode } from "react";
import {
  ArrowDownAZ,
  ArrowDownWideNarrow,
  CalendarClock,
  Download,
  ExternalLink,
  Info,
  Layers,
  Pencil,
  Trash2,
} from "lucide-react";
import {
  Button,
  createUiMemory,
  IconButton,
  CollectionFilterMenu,
  CollectionItems,
  CollectionPage,
  CollectionSearch,
  CollectionSortMenu,
  type CollectionSortDirection,
  CollectionViewToggle,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  useTouch,
  LibraryCreateShelf,
  LibrarySection,
  LibraryTypeIcon,
  LibraryVisualPreview,
  PaneLoading,
  MenuItem,
  MenuSeparator,
  notify,
  RenameItemDialog,
  Text,
  ToolbarDivider,
  useCollectionView,
  useConfirmDelete,
  type CollectionItem,
} from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import {
  projectStartsPort,
  type ProjectStartsHandle,
} from "@/features/spaces/overview/section_ports";
import { opensInDocs } from "@/features/spaces/docs/docs_route";
import { prefetchLibraryArtifact, warmLibraryAll } from "@/features/spaces/library/library_warmup";
import { ArtifactDetails } from "./ArtifactDetails";
import { useArtifactNames } from "./use_artifact_names";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, announceArtifactDeleted } from "./artifact_events";
import {
  ARTIFACT_VISUAL_LABELS,
  artifactDisplayTitle,
  artifactTypeLabel,
  artifactVersionsText,
  artifactVisualKind,
  formatArtifactBytes,
  formatArtifactRelativeDate,
  sortArtifacts,
  type ArtifactSortOrder,
  type ArtifactVisualKind,
} from "./artifact_kinds";
import type { Artifact } from "./artifact_types";
import { useArtifactManage } from "./artifact_access";
import { useArtifactThumbs } from "./use_artifact_content";
import { roomKinds, roomOf, roomPath, type RoomKind } from "@/features/spaces/rooms/room_kinds";
import { useSpaceArtifacts } from "./use_space_artifacts";
import { failureText, useNewLibraryDocument } from "./use_new_library_document";
import { libraryCreateItems, libraryStarters } from "./library_create";

const emptyProjectStarts: ProjectStartsHandle = {
  ask: () => undefined,
  dialog: null,
};

function useProjectStartsSafe(spaceId: string, projectId: string): ProjectStartsHandle {
  const hook = projectStartsPort.maybe();
  return hook ? hook(spaceId, projectId) : emptyProjectStarts;
}

const sortOptions = [
  {
    value: "updated",
    label: "Last updated",
    icon: CalendarClock,
    directions: ["Newest first", "Oldest first"],
  },
  { value: "name", label: "Name", icon: ArrowDownAZ, directions: ["A to Z", "Z to A"] },
  { value: "type", label: "Type", icon: Layers, directions: ["A to Z", "Z to A"] },
  {
    value: "size",
    label: "Size",
    icon: ArrowDownWideNarrow,
    directions: ["Largest first", "Smallest first"],
  },
] as const;

const ALL = "all";

const detailsMemory = createUiMemory<boolean>({
  scope: "library-details",
  normalize: (stored) => (typeof stored === "boolean" ? stored : undefined),
});

export function ArtifactsPage({
  spaceId,
  projectId,
  start,
  docsOnly,
  room,
  lead,
}: {
  room?: RoomKind;
  spaceId: string;
  projectId?: string;
  start?: ComponentProps<typeof FramedPage>["start"];
  docsOnly?: boolean;
  lead?: ReactNode;
}) {
  const everyArtifact = useSpaceArtifacts(spaceId);
  const { loaded, error, retry } = everyArtifact;
  const artifacts = useMemo(() => {
    const inProject = projectId
      ? everyArtifact.artifacts.filter((item) => item.project_id === projectId)
      : everyArtifact.artifacts;
    if (room) return inProject.filter((artifact) => roomKinds[room].opens(artifact.name));
    return docsOnly ? inProject.filter(opensInDocs) : inProject;
  }, [everyArtifact.artifacts, projectId, docsOnly, room]);
  const starts = useProjectStartsSafe(spaceId, projectId ?? "");
  const touch = useTouch();
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState(ALL);
  const [agent, setAgent] = useState(ALL);
  const [project, setProject] = useState(ALL);
  const [order, setOrder] = useState<ArtifactSortOrder>("updated");
  const [direction, setDirection] = useState<CollectionSortDirection>("asc");
  const [view, setView] = useCollectionView("space-artifacts", "list");
  const [renaming, setRenaming] = useState<Artifact | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const detailsShown = detailsMemory.useEntry("shown") ?? true;
  const setDetailsShown = (shown: boolean) => detailsMemory.set("shown", shown);
  const pickedArtifact = picked ? artifacts.find((artifact) => artifact.id === picked) : undefined;
  const { confirm, dialog } = useConfirmDelete();
  const manages = useArtifactManage(spaceId);

  const names = useArtifactNames(spaceId);

  useEffect(() => {
    warmLibraryAll();
  }, []);

  const thumbs = useArtifactThumbs(artifacts);
  const needle = query.trim().toLocaleLowerCase();
  const shown = useMemo(
    () =>
      sortArtifacts(
        artifacts.filter(
          (artifact) =>
            (kindFilter === ALL || artifactVisualKind(artifact) === kindFilter) &&
            (agent === ALL || artifact.agent_id === agent) &&
            (project === ALL || artifact.project_id === project) &&
            (!needle ||
              artifact.name.toLocaleLowerCase().includes(needle) ||
              artifactTypeLabel(artifact).toLocaleLowerCase().includes(needle)),
        ),
        order,
        direction,
      ),
    [artifacts, kindFilter, agent, project, needle, order, direction],
  );
  const [recentPerRow, setRecentPerRow] = useState(5);
  const { making, newDocument } = useNewLibraryDocument({
    spaceId,
    projectId,
    room,
    artifacts: everyArtifact.artifacts,
  });

  const openEntry = (artifact: Artifact) => {
    const kind = roomOf(artifact);
    if (kind) {
      requestOpenRoute(roomPath(spaceId, kind, artifact.id), true);
      return;
    }
    download(artifact);
  };

  const kindOptions = useMemo(
    () =>
      [
        ...new Set(artifacts.map((artifact) => artifactVisualKind(artifact))),
      ] as ArtifactVisualKind[],
    [artifacts],
  );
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
    announceArtifactDeleted(spaceId, artifact.id);
  };

  const madeBy = (artifact: Artifact) =>
    artifact.agent_id ? names.agent(artifact.agent_id) : names.member(artifact.created_by);

  const toItem = (artifact: Artifact): CollectionItem => {
    const thumb = thumbs[artifact.id];
    const visualKind = artifactVisualKind(artifact);
    const title = artifactDisplayTitle(artifact.name);
    return {
      id: artifact.id,
      title,
      icon: <LibraryTypeIcon kind={visualKind} />,
      preview: thumb ? (
        <img src={thumb} alt="" draggable={false} />
      ) : (
        <LibraryVisualPreview kind={visualKind} />
      ),
      category: artifactTypeLabel(artifact),
      updated: formatArtifactRelativeDate(artifact.updated_at),
      updatedAt: artifact.updated_at,
      creator: madeBy(artifact) || "Someone in this Space",
      metadata: {
        Size: formatArtifactBytes(artifact.size),
        Versions: artifactVersionsText(artifact.version_count),
        Project: artifact.project_id ? names.project(artifact.project_id) || "—" : "—",
      },
      sortValues: { Size: artifact.size, Versions: artifact.version_count },
      menuLabel: `Actions for ${title}`,
      menu: () => (
        <>
          <MenuItem
            icon={ExternalLink}
            label="Open in new tab"
            onSelect={() => openEntry(artifact)}
          />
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
      selectable: true,
      onOpen: () => openEntry(artifact),
      onPrepare: () => prefetchLibraryArtifact(artifact),
    };
  };
  const items = shown.map(toItem);
  const recentItems = sortArtifacts(artifacts, "updated", "asc").slice(0, recentPerRow).map(toItem);
  const pickOrOpen = (event: { detail: number }, id: string, open: () => void) => {
    if (event.detail === 1 && !touch) setPicked(id);
    else open();
  };

  const createItems = libraryCreateItems(making, newDocument);

  const filtered = kindFilter !== ALL || agent !== ALL || project !== ALL;
  const showCreate = !room && !docsOnly && !filtered && !needle;
  const showRecent = !filtered && !needle && recentItems.length > 0;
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
    <>
      {showCreate ? <LibraryCreateShelf items={createItems} /> : null}
      <EmptyState
        title="Nothing in your library yet"
        starters={libraryStarters(newDocument, () => starts.ask("Make "))}
      />
    </>
  ) : !items.length ? (
    <EmptyState title="No items match" line="Try another search or filter." />
  ) : (
    <>
      {showCreate ? <LibraryCreateShelf items={createItems} /> : null}
      {showRecent ? (
        <LibrarySection title="Recent">
          <CollectionItems
            view="grid"
            gridLayout="stage"
            items={recentItems}
            categoryLabel="Type"
            creatorLabel="Made by"
            showLastActivity
            selectedIds={picked ? [picked] : []}
            onSelect={pickOrOpen}
            onShownOrder={(_ids, perRow) => setRecentPerRow(Math.max(1, perRow))}
          />
        </LibrarySection>
      ) : null}
      <LibrarySection title="Artifacts" count={items.length}>
        <CollectionItems
          view={view}
          gridLayout="stage"
          items={items}
          columnSetId="space-artifacts"
          remember="space-artifacts"
          categoryLabel="Type"
          creatorLabel="Made by"
          fields={["Size", "Versions", "Project"]}
          showLastActivity
          selectedIds={picked ? [picked] : []}
          onSelect={pickOrOpen}
        />
      </LibrarySection>
    </>
  );

  const search = (
    <CollectionSearch
      aria-label="Search the library"
      placeholder="Search the library"
      containerClassName={touch ? "w-full flex-1" : undefined}
      value={query}
      onChange={(event) => setQuery(event.target.value)}
      onClear={() => setQuery("")}
    />
  );

  return (
    <FramedPage
      autoSaveId="space-artifacts"
      start={start}
      header={
        <>
          <FramedBar
            start={
              <div className="flex min-w-0 items-center gap-1.5">
                <MobileBackSlot />
                {lead ?? (
                  <Text size="page" weight="semibold">
                    Library
                  </Text>
                )}
              </div>
            }
          >
            {touch ? null : search}
            <CollectionFilterMenu
              label="Filter artifacts"
              active={filtered}
              onReset={() => {
                setKindFilter(ALL);
                setAgent(ALL);
                setProject(ALL);
              }}
              groups={[
                {
                  label: "Type",
                  value: kindFilter,
                  defaultValue: ALL,
                  onChange: setKindFilter,
                  options: [
                    { value: ALL, label: "All types" },
                    ...kindOptions.map((k) => ({
                      value: k,
                      label: ARTIFACT_VISUAL_LABELS[k],
                    })),
                  ],
                },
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
            <ToolbarDivider />
            <IconButton
              label={detailsShown ? "Hide details" : "Show details"}
              aria-pressed={detailsShown}
              onClick={() => setDetailsShown(!detailsShown)}
            >
              <Info />
            </IconButton>
            {room ? (
              <>
                <ToolbarDivider />
                <Button variant="primary" disabled={making} onClick={() => void newDocument(room)}>
                  {`New ${roomKinds[room].noun}`}
                </Button>
              </>
            ) : null}
          </FramedBar>
          {touch ? <FramedBar size="tools" start={search} /> : null}
        </>
      }
    >
      <div className="relative flex min-h-0 flex-1 flex-col">
        <CollectionPage>{body}</CollectionPage>
        {detailsShown && pickedArtifact ? (
          <ArtifactDetails
            key={pickedArtifact.id}
            artifact={pickedArtifact}
            names={names}
            manages={manages(pickedArtifact)}
            floating
            onClose={() => setDetailsShown(false)}
          />
        ) : null}
      </div>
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
