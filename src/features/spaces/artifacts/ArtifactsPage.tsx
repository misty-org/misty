import { useEffect, useMemo, useState, type ComponentProps, type ReactNode } from "react";
import { useSearchParams } from "react-router-dom";
import { Download, ExternalLink, FileSearch, Info, Pencil, Trash2, Upload } from "lucide-react";
import {
  Button,
  createUiMemory,
  IconButton,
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
  SidePanel,
  Text,
  ToolbarDivider,
  useCollectionView,
  useConfirmDelete,
  type CollectionItem,
} from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import { opensInDocs } from "@/features/spaces/docs/docs_route";
import { prefetchLibraryArtifact, warmLibraryAll } from "@/features/spaces/library/library_warmup";
import { ArtifactDetails } from "./ArtifactDetails";
import { useArtifactNames } from "./use_artifact_names";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, announceArtifactDeleted } from "./artifact_events";
import {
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
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { useArtifactProjects } from "./use_artifact_projects";
import { useLibraryUpload } from "./use_library_upload";
import { useSpaceArtifacts } from "./use_space_artifacts";
import { failureText, useNewLibraryDocument } from "./use_new_library_document";
import { libraryCreateItems } from "./library_create";
import { ArtifactFilters, ALL, sortOptions } from "./ArtifactFilters";

const detailsMemory = createUiMemory<boolean>({
  scope: "library-details",
  normalize: (stored) => (typeof stored === "boolean" ? stored : undefined),
});

type Section = "recent" | "artifacts";

type LibraryProps = {
  room?: RoomKind;
  spaceId: string;
  projectId?: string;
  start?: ComponentProps<typeof FramedPage>["start"];
  docsOnly?: boolean;
  lead?: ReactNode;
};

export function ArtifactsPage(props: LibraryProps) {
  const [params] = useSearchParams();
  const initialId = params.get("artifact");
  return (
    <Library
      key={`${props.spaceId}:${props.projectId ?? ""}:${initialId ?? ""}`}
      {...props}
      initialId={initialId}
    />
  );
}

function Library(props: LibraryProps & { initialId: string | null }) {
  const { spaceId, projectId, start, docsOnly, room, lead, initialId } = props;
  const everyArtifact = useSpaceArtifacts(spaceId);
  const { loaded, error, retry } = everyArtifact;
  const links = useArtifactProjects(spaceId, everyArtifact.artifacts);
  const { projects } = links;
  const artifacts = useMemo(() => {
    const inProject = projectId
      ? everyArtifact.artifacts.filter((item) => projects.get(item.id)?.includes(projectId))
      : everyArtifact.artifacts;
    if (room) return inProject.filter((artifact) => roomKinds[room].opens(artifact.name));
    return docsOnly ? inProject.filter(opensInDocs) : inProject;
  }, [everyArtifact.artifacts, projects, projectId, docsOnly, room]);
  const touch = useTouch();
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState(ALL);
  const [agent, setAgent] = useState(ALL);
  const [project, setProject] = useState(ALL);
  const [order, setOrder] = useState<ArtifactSortOrder>("updated");
  const [direction, setDirection] = useState<CollectionSortDirection>("asc");
  const [view, setView] = useCollectionView("space-artifacts", "list");
  const [renaming, setRenaming] = useState<Artifact | null>(null);
  const [selection, setSelection] = useState({ id: initialId, section: "artifacts" as Section });
  const picked = selection.id;
  const setPicked = (id: string | null, section: Section = "artifacts") =>
    setSelection({ id, section });
  const [linkedDetails, setLinkedDetails] = useState(Boolean(initialId));
  const remembered = detailsMemory.useEntry("shown") ?? true;
  const detailsShown = linkedDetails || remembered;
  const setDetailsShown = (shown: boolean) => {
    setLinkedDetails(false);
    detailsMemory.set("shown", shown);
  };
  const closeDetails = () => setDetailsShown(false);
  const { confirm, dialog } = useConfirmDelete();
  const manages = useArtifactManage(spaceId);

  const names = useArtifactNames(spaceId);
  const projectNames = (id: string) =>
    projects.get(id)?.map(names.project).filter(Boolean).join(", ") ?? "";
  const canWrite = useSpaceCan(spaceId, "artifacts.write");
  const upload = useLibraryUpload(spaceId, setPicked);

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
            (project === ALL || projects.get(artifact.id)?.includes(project)) &&
            (!needle ||
              artifact.name.toLocaleLowerCase().includes(needle) ||
              artifactTypeLabel(artifact).toLocaleLowerCase().includes(needle)),
        ),
        order,
        direction,
      ),
    [artifacts, kindFilter, agent, project, projects, needle, order, direction],
  );
  const pickedArtifact = shown.find((artifact) => artifact.id === picked);
  useEffect(() => {
    if (loaded && picked && !pickedArtifact && !links.loading)
      setSelection({ id: null, section: "artifacts" });
  }, [loaded, picked, pickedArtifact, links.loading]);
  const [recentPerRow, setRecentPerRow] = useState(5);
  const { making, newDocument } = useNewLibraryDocument({
    spaceId,
    room,
    artifacts: everyArtifact.artifacts,
  });

  const openEntry = (artifact: Artifact, section: Section) => {
    const kind = roomOf(artifact);
    if (kind) {
      requestOpenRoute(roomPath(spaceId, kind, artifact.id), true);
      return;
    }
    if (touch) download(artifact);
    else {
      setPicked(artifact.id, section);
      setDetailsShown(true);
    }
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
    ...new Set(artifacts.flatMap((artifact) => projects.get(artifact.id) ?? [])),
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

  const toItem =
    (section: Section) =>
    (artifact: Artifact): CollectionItem => {
      const thumb = thumbs[artifact.id];
      const visualKind = artifactVisualKind(artifact);
      const title = artifactDisplayTitle(artifact.name);
      return {
        id: artifact.id,
        title,
        icon: <LibraryTypeIcon kind={visualKind} />,
        preview: thumb ? (
          <img src={thumb} alt="" draggable={false} />
        ) : visualKind === "file" || visualKind === "video" ? (
          <span className="flex flex-col items-center gap-2">
            <LibraryTypeIcon kind={visualKind} />
            <Text size="meta" tone="muted">
              {artifactTypeLabel(artifact)} · {formatArtifactBytes(artifact.size)}
            </Text>
          </span>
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
          Project: projectNames(artifact.id) || "—",
        },
        sortValues: { Size: artifact.size, Versions: artifact.version_count },
        menuLabel: `Actions for ${title}`,
        menu: () => (
          <>
            <MenuItem
              icon={roomOf(artifact) ? ExternalLink : FileSearch}
              label={roomOf(artifact) ? "Open in new tab" : "Preview"}
              onSelect={() => openEntry(artifact, section)}
            />
            <MenuItem icon={Download} label="Download" onSelect={() => download(artifact)} />
            {!touch && canWrite ? (
              <MenuItem
                icon={Upload}
                label="Upload new version"
                disabled={upload.busy}
                onSelect={() => void upload.pick(artifact)}
              />
            ) : null}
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
        onOpen: () => openEntry(artifact, section),
        onPrepare: () => prefetchLibraryArtifact(artifact),
      };
    };
  const items = shown.map(toItem("artifacts"));
  const recentItems = sortArtifacts(artifacts, "updated", "asc")
    .slice(0, recentPerRow)
    .map(toItem("recent"));
  const pickOrOpen =
    (section: Section) => (event: { detail: number }, id: string, open: () => void) => {
      if (event.detail === 1 && !touch) setPicked(id, section);
      else open();
    };

  const createItems = libraryCreateItems(making, newDocument);

  const filtered = kindFilter !== ALL || agent !== ALL || project !== ALL;
  const showCreate = canWrite && !projectId && !room && !docsOnly && !filtered && !needle;
  const showRecent = !filtered && !needle && recentItems.length > 0;
  const inRecent =
    showRecent && selection.section === "recent" && recentItems.some((item) => item.id === picked);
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
  ) : projectId && links.error ? (
    <ErrorState
      title="Project files couldn’t load"
      action={{ label: "Try again", onClick: () => void links.retry({ force: true }) }}
    />
  ) : projectId && links.loading ? (
    <PaneLoading label="Loading project files" />
  ) : !artifacts.length ? (
    <>
      {showCreate ? <LibraryCreateShelf items={createItems} /> : null}
      <EmptyState
        title={projectId ? "No files linked to this project" : "Nothing in your library yet"}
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
            selectedIds={picked && inRecent ? [picked] : []}
            onSelect={pickOrOpen("recent")}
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
          selectedIds={picked && !inRecent ? [picked] : []}
          onSelect={pickOrOpen("artifacts")}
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
      end={
        detailsShown && !touch
          ? {
              id: "details",
              label: "Resize library details",
              width: 360,
              minWidth: 280,
              narrow: pickedArtifact ? "cover" : "hide",
              content: pickedArtifact ? (
                <ArtifactDetails
                  key={pickedArtifact.id}
                  artifact={pickedArtifact}
                  names={names}
                  projectNames={projectNames(pickedArtifact.id)}
                  manages={manages(pickedArtifact)}
                  onClose={closeDetails}
                />
              ) : (
                <SidePanel label="Library details" name="Details" onClose={closeDetails}>
                  <EmptyState icon={FileSearch} line="Select an artifact" />
                </SidePanel>
              ),
            }
          : null
      }
      toolbar={
        <>
          <FramedBar
            start={
              <div className="flex min-w-0 items-center gap-2">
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
            {!touch && canWrite && !projectId && !room && !docsOnly ? (
              <IconButton
                label={upload.busy ? "Uploading files" : "Upload files"}
                disabled={upload.busy || !loaded}
                onClick={() => void upload.pick()}
              >
                <Upload />
              </IconButton>
            ) : null}
            <ArtifactFilters
              filtered={filtered}
              kindFilter={kindFilter}
              setKindFilter={setKindFilter}
              agent={agent}
              setAgent={setAgent}
              project={project}
              setProject={setProject}
              kindOptions={kindOptions}
              agentOptions={agentOptions}
              projectOptions={projectId ? [] : projectOptions}
              names={names}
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
      <CollectionPage
        onClick={(event) => {
          if (
            !(event.target as HTMLElement).closest(
              "button, a, [role=button], [data-collection-row]",
            )
          )
            setPicked(null);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape" && !event.defaultPrevented) setPicked(null);
        }}
      >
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
    </FramedPage>
  );
}
