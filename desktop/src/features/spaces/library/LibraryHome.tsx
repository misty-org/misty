import { useEffect, useMemo, useState } from "react";
import { CloudOff, Library } from "lucide-react";
import {
  CollectionItems,
  CollectionPage,
  EmptyState,
  ErrorState,
  LibraryCreateShelf,
  LibraryNotebookPreview,
  LibrarySection,
  LibraryVisualPreview,
  OnlyYouMark,
  PaneLoading,
  type CollectionItem,
  type LibraryCreateItem,
} from "@misty-ui/desktop";
import { libraryMatches, updatedSince } from "@misty/core/files/libraryList";
import { openMigrationModal } from "@features/account/migrations";
import {
  artifactVersionsText,
  formatArtifactBytes,
  formatArtifactRelativeDate,
  sortArtifacts,
} from "@features/spaces/artifacts/artifactKinds";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import { useArtifactThumbs } from "@features/spaces/artifacts/useArtifactContent";
import { prefetchLibraryArtifact, warmLibraryKind } from "./libraryWarmup";
import { useLibrary } from "./LibraryProvider";
import { ItemIcon, ItemMenu } from "./LibraryMenus";
import { LibrarySelectionBar } from "./LibrarySelectionBar";
import { ALL, type HomeView, type Section } from "./libraryHomeView";
import { isShared, kindName, kindOf, titleOf } from "./libraryShelf";

function useCards(items: Artifact[]) {
  const { shelf, nameOf, open } = useLibrary();
  const thumbs = useArtifactThumbs(items.filter((item) => !item.notebook));
  return (item: Artifact): CollectionItem => {
    const notes = item.notebook ? shelf.childrenOf(item.id) : [];
    const title = titleOf(item);
    return {
      id: item.id,
      title,
      icon: <ItemIcon item={item} />,
      category: item.notebook
        ? `${notes.length} note${notes.length === 1 ? "" : "s"}`
        : kindName(item),
      updated: formatArtifactRelativeDate(item.updated_at),
      updatedAt: item.updated_at,
      creator: nameOf(item.created_by),
      preview: item.notebook ? (
        <LibraryNotebookPreview
          pages={notes.map((note) => ({
            id: note.id,
            title: titleOf(note),
            icon: <ItemIcon item={note} />,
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
  const {
    show,
    view,
    kindFilter,
    updated,
    order,
    direction,
    selection,
    selectedIds,
    picked,
    setPicked,
    setSelectedIds,
  } = home;
  const [recentPerRow, setRecentPerRow] = useState(5);
  const words = home.query.trim().toLocaleLowerCase();
  const filtered = show !== ALL || kindFilter.length > 0 || updated !== ALL;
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
    (section: Section) =>
    (
      event: { detail: number; metaKey?: boolean; ctrlKey?: boolean; shiftKey?: boolean },
      id: string,
      openItem: () => void,
    ) => {
      if (event.detail !== 1) {
        openItem();
        return;
      }
      if (event.metaKey || event.ctrlKey) {
        const current = selection.section === section ? selectedIds : [];
        const exists = current.includes(id);
        setSelectedIds(exists ? current.filter((item) => item !== id) : [...current, id], section);
        return;
      }
      if (event.shiftKey && selection.section === section && selectedIds.length > 0) {
        const list = section === "recent" ? recentArtifacts : shown;
        const anchor = list.findIndex((item) => item.id === selectedIds[selectedIds.length - 1]);
        const target = list.findIndex((item) => item.id === id);
        if (anchor >= 0 && target >= 0) {
          const [lo, hi] = anchor < target ? [anchor, target] : [target, anchor];
          setSelectedIds(
            list.slice(lo, hi + 1).map((item) => item.id),
            section,
          );
          return;
        }
      }
      setPicked(id, section);
    };

  const selectedArtifacts = useMemo(
    () => selectedIds.flatMap((id) => shelf.find(id) ?? []),
    [selectedIds, shelf],
  );
  const createItems: LibraryCreateItem[] = [
    {
      kind: "page",
      label: "Note",
      onCreate: () => start("page", { shared: false }),
      onPrepare: () => void warmLibraryKind("page"),
    },
    {
      kind: "docs",
      label: "Doc",
      onCreate: () => start("docs", { shared: false }),
      onPrepare: () => void warmLibraryKind("docs"),
    },
    {
      kind: "sheets",
      label: "Sheet",
      onCreate: () => start("sheets", { shared: false }),
      onPrepare: () => void warmLibraryKind("sheets"),
    },
    {
      kind: "slides",
      label: "Slides",
      onCreate: () => start("slides", { shared: false }),
      onPrepare: () => void warmLibraryKind("slides"),
    },
    {
      kind: "whiteboard",
      label: "Whiteboard",
      onCreate: () => start("whiteboard", { shared: false }),
      onPrepare: () => void warmLibraryKind("whiteboard"),
    },
    {
      kind: "notebook",
      label: "Notebook",
      onCreate: () => start("notebook", { shared: false }),
      onPrepare: () => void warmLibraryKind("page"),
    },
  ];

  const showCreate = canWrite && !filtered && !words;

  if (!loaded)
    return error ? (
      <ErrorState
        icon={CloudOff}
        title="The library couldn’t load"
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
        <div className="flex min-h-0 flex-1">
          <EmptyState
            icon={showCreate ? Library : undefined}
            title={
              show === "shared"
                ? "Nothing shared yet"
                : show === "private"
                  ? "Nothing private yet"
                  : "Nothing in your library yet"
            }
            explain={showCreate}
            line={
              showCreate
                ? "Start with a note, document, or notebook above, or bring in existing notes."
                : undefined
            }
            action={
              showCreate
                ? {
                    label: "Import notes",
                    variant: "secondary",
                    onClick: () => openMigrationModal("library"),
                  }
                : undefined
            }
          />
        </div>
      </CollectionPage>
    );
  }

  if (!items.length) {
    return (
      <CollectionPage>
        <EmptyState title="No items match" explain line="Try another search or filter." />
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
      {selectedArtifacts.length > 1 && canWrite ? (
        <LibrarySelectionBar items={selectedArtifacts} onDone={() => setPicked(null)} />
      ) : null}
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
            selectedIds={inRecent ? selectedIds : []}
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
          selectedIds={!inRecent ? selectedIds : []}
          onSelect={pickOrOpen("artifacts")}
          drag={
            canWrite
              ? {
                  canDropHere: () => false,
                  onDrop: (target: string | null, ids: string[]) => {
                    if (!target) return;
                    const dest = shelf.find(target);
                    if (!dest) return;
                    for (const id of ids) {
                      const item = shelf.find(id);
                      if (item && item.id !== dest.id && !shelf.isDescendant(dest.id, item.id)) {
                        change(
                          item,
                          dest.notebook && !item.notebook
                            ? { notebookId: dest.id, parentArtifactId: null }
                            : { parentArtifactId: dest.id, notebookId: null },
                        );
                      }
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
