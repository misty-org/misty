import { useState } from "react";
import { Plus } from "lucide-react";
import {
  ChoiceGroup,
  CollectionItems,
  CollectionPage,
  CollectionViewToggle,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  FramedBar,
  LibraryNotebookPreview,
  LibrarySection,
  LibraryVisualPreview,
  MenuTrigger,
  PaneLoading,
  SearchField,
  Text,
  useCollectionView,
  useTouch,
  type CollectionItem,
  OnlyYouMark,
} from "@misty/ui";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import {
  formatArtifactBytes,
  formatArtifactRelativeDate,
} from "@/features/spaces/artifacts/artifact_kinds";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { LibraryZipButton } from "@/features/spaces/artifacts/LibraryZipButton";
import { useArtifactThumbs } from "@/features/spaces/artifacts/use_artifact_content";
import { prefetchLibraryArtifact } from "./library_warmup";
import { useLibrary } from "./LibraryProvider";
import { ItemIcon, ItemMenu, NewAnything } from "./LibraryMenus";
import { isShared, kindName, kindOf, titleOf } from "./library_shelf";

export type Show = "all" | "private" | "shared";

export function useHomeView() {
  const [show, setShow] = useState<Show>("all");
  const [view, setView] = useCollectionView("library-home", "grid");
  const [query, setQuery] = useState("");
  return { show, setShow, view, setView, query, setQuery };
}
export type HomeView = ReturnType<typeof useHomeView>;

const byUpdate = (a: Artifact, b: Artifact) => b.updated_at.localeCompare(a.updated_at);

export function LibraryHomeBar({ home }: { home: HomeView }) {
  const { spaceId, shelf, canWrite } = useLibrary();
  const touch = useTouch();
  const search = (
    <SearchField
      wide
      aria-label="Search the library"
      placeholder="Search the library"
      value={home.query}
      onChange={(event) => home.setQuery(event.target.value.slice(0, 2048))}
      onClear={() => home.setQuery("")}
    />
  );
  return (
    <>
      <FramedBar
        start={
          <div className="flex min-w-0 items-center gap-2">
            <MobileBackSlot />
            <Text size="page" weight="semibold" tone="bright">
              {touch ? "Library" : "Home"}
            </Text>
          </div>
        }
      >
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
        {touch ? null : (
          <LibraryZipButton
            space={spaceId}
            files={shelf.items.filter((item) => kindOf(item) !== "page" && !item.notebook)}
          />
        )}
        <CollectionViewToggle value={home.view} onChange={home.setView} />
        {canWrite ? (
          <DropdownMenu>
            <MenuTrigger icon={Plus} label="New" value="New" />
            <DropdownMenuContent align="end">
              <NewAnything shared={home.show === "shared"} />
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </FramedBar>
      {touch ? <FramedBar size="tools" start={search} /> : null}
    </>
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
      metadata: { "Who can see it": isShared(item) ? "Shared" : "Private" },
      dropTarget: item.notebook === true,
      menuLabel: `${title} actions`,
      menu: () => <ItemMenu item={item} />,
      onOpen: () => open(item),
      onPrepare: () => prefetchLibraryArtifact(item),
    };
  };
}

export function LibraryHome({ home }: { home: HomeView }) {
  const { shelf, loaded, error, retry, canWrite, start, change } = useLibrary();
  const { show, view } = home;
  const words = home.query.trim().toLocaleLowerCase();
  const all = (words ? shelf.items : shelf.top)
    .filter((item) => show === "all" || isShared(item) === (show === "shared"))
    .filter((item) => !words || titleOf(item).toLocaleLowerCase().includes(words))
    .sort(byUpdate);
  const card = useCards(all);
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
  if (!all.length)
    return words ? (
      <EmptyState title="Nothing found" />
    ) : (
      <EmptyState
        title={
          show === "shared"
            ? "Nothing shared yet"
            : show === "private"
              ? "Nothing private yet"
              : "Your library is empty"
        }
        action={
          canWrite
            ? {
                label: "New notebook",
                icon: Plus,
                onClick: () => start("notebook", { shared: show === "shared" }),
              }
            : undefined
        }
      />
    );
  const books = all.filter((item) => item.notebook).map(card);
  const pages = all.filter((item) => !item.notebook).map(card);
  const rows = (items: CollectionItem[], label: string) => (
    <CollectionItems
      items={items}
      view={view}
      gridLayout="stage"
      listIcons="inline"
      categoryLabel={label}
      creatorLabel="Made by"
      fields={["Who can see it"]}
      columnSetId={`library-${label}`}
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
  );
  return (
    <CollectionPage>
      {view === "list" ? (
        rows([...books, ...pages], "Type")
      ) : (
        <>
          {books.length ? (
            <LibrarySection title="Notebooks" count={books.length}>
              {rows(books, "Pages")}
            </LibrarySection>
          ) : null}
          {pages.length ? (
            <LibrarySection title="Pages" count={pages.length}>
              {rows(pages, "Type")}
            </LibrarySection>
          ) : null}
        </>
      )}
    </CollectionPage>
  );
}
