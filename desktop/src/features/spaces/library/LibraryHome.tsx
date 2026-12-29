import { useEffect, useMemo, useState } from "react";
import {
  ArrowDownAZ,
  ArrowDownWideNarrow,
  CalendarClock,
  Info,
  Layers,
  Plus,
  Upload,
} from "lucide-react";
import {
  ChoiceGroup,
  CollectionFilterMenu,
  CollectionItems,
  CollectionPage,
  CollectionSearch,
  CollectionSortMenu,
  CollectionViewToggle,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  LibraryCreateShelf,
  LibraryNotebookPreview,
  LibrarySection,
  LibraryVisualPreview,
  MenuTrigger,
  OnlyYouMark,
  PaneLoading,
  Separator,
  ToolbarDivider,
  createUiMemory,
  useCollectionView,
  useTouch,
  type CollectionItem,
  type CollectionSortDirection,
  type LibraryCreateItem,
} from "@misty/ui";
import { libraryMatches, updatedSince } from "@misty/work/files/library_list";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import {
  ARTIFACT_VISUAL_LABELS,
  artifactVersionsText,
  formatArtifactBytes,
  formatArtifactRelativeDate,
  sortArtifacts,
  type ArtifactSortOrder,
  type ArtifactVisualKind,
} from "@/features/spaces/artifacts/artifact_kinds";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { LibraryZipButton } from "@/features/spaces/artifacts/LibraryZipButton";
import { useArtifactThumbs } from "@/features/spaces/artifacts/use_artifact_content";
import { prefetchLibraryArtifact, warmLibraryKind } from "./library_warmup";
import { useLibrary } from "./LibraryProvider";
import { ItemIcon, ItemMenu, NewAnything } from "./LibraryMenus";
import { isShared, kindName, kindOf, titleOf } from "./library_shelf";

export type Show = "all" | "private" | "shared";
type Section = "recent" | "artifacts";

const ALL = "all";

const detailsMemory = createUiMemory<boolean>({
  scope: "library-details",
  normalize: (stored) => (typeof stored === "boolean" ? stored : undefined),
});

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

export function useHomeView() {
  const [show, setShow] = useState<Show>("all");
  const [view, setView] = useCollectionView("library-home", "list");
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState<string[]>([]);
  const [updated, setUpdated] = useState(ALL);
  const [order, setOrder] = useState<ArtifactSortOrder>("updated");
  const [direction, setDirection] = useState<CollectionSortDirection>("asc");
  const [selection, setSelection] = useState<{ id: string | null; section: Section }>({
    id: null,
    section: "artifacts",
  });
  const detailsShown = detailsMemory.useEntry("shown") ?? true;
  const setDetailsShown = (shown: boolean) => detailsMemory.set("shown", shown);
  const setPicked = (id: string | null, section: Section = "artifacts") =>
    setSelection({ id, section });
  return {
    show,
    setShow,
    view,
    setView,
    query,
    setQuery,
    kindFilter,
    setKindFilter,
    updated,
    setUpdated,
    order,
    setOrder,
    direction,
    setDirection,
    selection,
    picked: selection.id,
    setPicked,
    detailsShown,
    setDetailsShown,
  };
}
export type HomeView = ReturnType<typeof useHomeView>;

export function LibraryHomeBar({ home }: { home: HomeView }) {
  const { spaceId, spaceName, shelf, loaded, canWrite, upload, uploading } = useLibrary();
  const touch = useTouch();
  const filtered = home.kindFilter.length > 0 || home.updated !== ALL;
  const kindOptions = useMemo(
    () => [...new Set(shelf.items.map((item) => kindOf(item)))] as ArtifactVisualKind[],
    [shelf.items],
  );
  const search = (
    <CollectionSearch
      aria-label="Search the library"
      placeholder="Search the library"
      containerClassName="w-full flex-1"
      value={home.query}
      onChange={(event) => home.setQuery(event.target.value.slice(0, 2048))}
      onClear={() => home.setQuery("")}
    />
  );
  return (
    <div className="@container/library-bar flex min-w-0 flex-col">
      <FramedBar
        aria-label="Library"
        start={
          <div className="flex min-w-0 items-center gap-2">
            <MobileBackSlot />
            <ChoiceGroup<Show>
              label="Show"
              value={home.show}
              onChange={home.setShow}
              options={[
                { value: "all", label: "All" },
                { value: "private", label: "Private" },
                { value: "shared", label: "Shared" },
              ]}
            />
          </div>
        }
      >
        {touch ? null : (
          <div className="hidden @[760px]/library-bar:flex">
            <CollectionSearch
              aria-label="Search the library"
              placeholder="Search the library"
              containerClassName="w-44 xl:w-52"
              value={home.query}
              onChange={(event) => home.setQuery(event.target.value.slice(0, 2048))}
              onClear={() => home.setQuery("")}
            />
          </div>
        )}
        {!touch && canWrite ? (
          <IconButton
            label={uploading ? "Uploading files" : "Upload files"}
            disabled={uploading || !loaded}
            onClick={() => upload({ shared: home.show === "shared" })}
          >
            <Upload />
          </IconButton>
        ) : null}
        {touch ? null : (
          <LibraryZipButton
            space={spaceId}
            files={shelf.items.filter((item) => kindOf(item) !== "page" && !item.notebook)}
          />
        )}
        <CollectionFilterMenu
          label="Filter library"
          active={filtered}
          onReset={() => {
            home.setKindFilter([]);
            home.setUpdated(ALL);
          }}
          groups={[
            {
              label: "Type",
              value: ALL,
              picked: home.kindFilter,
              defaultValue: ALL,
              onChange: () => home.setKindFilter([]),
              onToggle: (kind, on) =>
                home.setKindFilter(
                  kind === ALL
                    ? []
                    : on
                      ? [...home.kindFilter, kind]
                      : home.kindFilter.filter((k) => k !== kind),
                ),
              options: [
                { value: ALL, label: "All types" },
                ...kindOptions.map((k) => ({
                  value: k,
                  label: ARTIFACT_VISUAL_LABELS[k],
                })),
              ],
            },
            {
              label: "Updated",
              value: home.updated,
              defaultValue: ALL,
              onChange: home.setUpdated,
              options: [
                { value: ALL, label: "Any time" },
                { value: "today", label: "Today" },
                { value: "week", label: "Last 7 days" },
                { value: "month", label: "Last 30 days" },
              ],
            },
          ]}
        />
        <CollectionSortMenu
          value={home.order}
          options={sortOptions}
          onChange={(next) => {
            home.setOrder(next);
            home.setDirection("asc");
          }}
          direction={home.direction}
          onDirectionChange={home.setDirection}
        />
        <ToolbarDivider />
        <CollectionViewToggle value={home.view} onChange={home.setView} />
        <ToolbarDivider />
        {touch ? null : (
          <IconButton
            label={home.detailsShown ? "Hide details" : "Show details"}
            aria-pressed={home.detailsShown}
            onClick={() => home.setDetailsShown(!home.detailsShown)}
          >
            <Info />
          </IconButton>
        )}
        {canWrite ? (
          <DropdownMenu>
            <MenuTrigger icon={Plus} label="New" value="New" />
            <DropdownMenuContent align="end">
              <NewAnything shared={home.show === "shared"} />
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </FramedBar>
      <div className={touch ? undefined : "@[760px]/library-bar:hidden"}>
        <Separator />
        <FramedBar size="tools" start={search} />
      </div>
    </div>
  );
}

function useCards(items: Artifact[]) {
  const { shelf, nameOf, open } = useLibrary();
  const thumbs = useArtifactThumbs(items.filter((item) => !item.notebook));
  return (item: Artifact): CollectionItem => {
    const pages = item.notebook ? shelf.pagesIn(item.id) : [];
    const title = titleOf(item);
    return {
      id: item.id,
      title,
      icon: <ItemIcon item={item} />,
      category: item.notebook
        ? `${pages.length} page${pages.length === 1 ? "" : "s"}`
        : kindName(item),
      updated: formatArtifactRelativeDate(item.updated_at),
      updatedAt: item.updated_at,
      creator: nameOf(item.created_by),
      preview: item.notebook ? (
        <LibraryNotebookPreview
          pages={pages.map((page) => ({
            id: page.id,
            title: titleOf(page),
            icon: <ItemIcon item={page} />,
          }))}
        />
      ) : (
        <LibraryVisualPreview
          kind={kindOf(item)}
          thumbnail={thumbs[item.id]}
          fileDetails={`${kindName(item)} (${formatArtifactBytes(item.size)})`}
        />
      ),
      marks: isShared(item) ? undefined : <OnlyYouMark />,
      metadata: {
        Size: formatArtifactBytes(item.size),
        Versions: artifactVersionsText(item.version_count),
        "Who can see it": isShared(item) ? "Shared" : "Private",
      },
      sortValues: { Size: item.size, Versions: item.version_count },
      menuLabel: `Actions for ${title}`,
      menu: () => <ItemMenu item={item} />,
      selectable: true,
      onOpen: () => open(item),
      onPrepare: () => prefetchLibraryArtifact(item),
    };
  };
}

export function LibraryHome({ home }: { home: HomeView }) {
  const { shelf, loaded, error, retry, canWrite, start, change } = useLibrary();
  const touch = useTouch();
  const { show, view, kindFilter, updated, order, direction, selection, picked, setPicked } = home;
  const [recentPerRow, setRecentPerRow] = useState(5);
  const words = home.query.trim().toLocaleLowerCase();
  const filtered = kindFilter.length > 0 || updated !== ALL;
  const since = updatedSince(updated, Date.now());

  const scoped = useMemo(
    () =>
      (words || filtered ? shelf.items : shelf.top).filter(
        (item) => show === "all" || isShared(item) === (show === "shared"),
      ),
    [shelf.items, shelf.top, show, words, filtered],
  );

  const shown = useMemo(
    () =>
      sortArtifacts(
        scoped.filter(
          (item) =>
            (!kindFilter.length || kindFilter.includes(kindOf(item))) &&
            (since === null || Date.parse(item.updated_at) >= since) &&
            libraryMatches(item, words),
        ),
        order,
        direction,
      ),
    [scoped, kindFilter, since, words, order, direction],
  );

  const recentArtifacts = useMemo(
    () => sortArtifacts(scoped, "updated", "asc").slice(0, recentPerRow),
    [scoped, recentPerRow],
  );

  useEffect(() => {
    if (loaded && picked && !shown.some((item) => item.id === picked)) {
      setPicked(null);
    }
  }, [loaded, picked, shown, setPicked]);

  const thumbTargets = useMemo(() => {
    const byId = new Map<string, Artifact>();
    for (const item of shown) byId.set(item.id, item);
    for (const item of recentArtifacts) byId.set(item.id, item);
    return [...byId.values()];
  }, [shown, recentArtifacts]);

  const card = useCards(thumbTargets);

  const pickOrOpen =
    (section: Section) => (event: { detail: number }, id: string, openItem: () => void) => {
      if (event.detail === 1 && !touch) setPicked(id, section);
      else openItem();
    };

  const createItems: LibraryCreateItem[] = [
    {
      kind: "docs",
      label: "Docs",
      onCreate: () => start("docs", { shared: show === "shared" }),
      onPrepare: () => void warmLibraryKind("docs"),
    },
    {
      kind: "slides",
      label: "Slides",
      onCreate: () => start("slides", { shared: show === "shared" }),
      onPrepare: () => void warmLibraryKind("slides"),
    },
    {
      kind: "sheets",
      label: "Sheets",
      onCreate: () => start("sheets", { shared: show === "shared" }),
      onPrepare: () => void warmLibraryKind("sheets"),
    },
    {
      kind: "notebook",
      label: "Notebook",
      onCreate: () => start("notebook", { shared: show === "shared" }),
      onPrepare: () => void warmLibraryKind("page"),
    },
    {
      kind: "whiteboard",
      label: "Whiteboard",
      onCreate: () => start("whiteboard", { shared: show === "shared" }),
      onPrepare: () => void warmLibraryKind("whiteboard"),
    },
  ];

  const showCreate = canWrite && !filtered && !words;

  if (!loaded)
    return error ? (
      <ErrorState
        title="The library couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    ) : (
      <PaneLoading label="Loading the library" />
    );

  const items = shown.map(card);
  const recentItems = recentArtifacts.map(card);
  const showRecent = !filtered && !words && recentItems.length > 0;
  const inRecent =
    showRecent && selection.section === "recent" && recentItems.some((item) => item.id === picked);

  if (!scoped.length) {
    return (
      <CollectionPage>
        {showCreate ? <LibraryCreateShelf items={createItems} /> : null}
        <EmptyState
          title={
            show === "shared"
              ? "Nothing shared yet"
              : show === "private"
                ? "Nothing private yet"
                : "Nothing in your library yet"
          }
        />
      </CollectionPage>
    );
  }

  if (!items.length) {
    return (
      <CollectionPage>
        <EmptyState title="No items match" line="Try another search or filter." />
      </CollectionPage>
    );
  }

  return (
    <CollectionPage
      onClick={(event) => {
        if (
          !(event.target as HTMLElement).closest(
            "button, a, [role=button], [data-collection-row], [data-collection-item]",
          )
        )
          setPicked(null);
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.defaultPrevented) setPicked(null);
      }}
    >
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
      <LibrarySection title="Library" count={items.length}>
        <CollectionItems
          view={view}
          gridLayout="stage"
          listIcons="inline"
          items={items}
          columnSetId="space-artifacts"
          remember="space-artifacts"
          categoryLabel="Type"
          creatorLabel="Made by"
          fields={["Size", "Versions", "Who can see it"]}
          showLastActivity
          selectedIds={picked && !inRecent ? [picked] : []}
          onSelect={pickOrOpen("artifacts")}
          drag={
            canWrite
              ? {
                  canDropHere: () => false,
                  onDrop: (target: string | null, ids: string[]) => {
                    if (!target) return;
                    for (const id of ids) {
                      const item = shelf.find(id);
                      if (item && !item.notebook) change(item, { notebookId: target });
                    }
                  },
                }
              : undefined
          }
        />
      </LibrarySection>
    </CollectionPage>
  );
}
