import { useState, type DragEvent, type ReactNode } from "react";
import { House, Plus, Trash2 } from "lucide-react";
import {
  cn,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  FoldChevron,
  LibraryDrop,
  MenuTrigger,
  NavBranch,
  NavGroupHeading,
  NavList,
  NavRow,
  OnlyYouMark,
  NavRowLabel,
  Pressable,
  RowActions,
  RowTools,
  SearchField,
  Text,
} from "@misty/ui";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { prefetchLibraryArtifact } from "./library_warmup";
import { useLibrary } from "./LibraryProvider";
import { ItemIcon, ItemMenu, NewAnything, NewPages } from "./LibraryMenus";
import {
  toggleNotebook,
  toggleSection,
  useFoldedSections,
  useOpenNotebooks,
} from "./library_memory";
import { isShared, kindName, titleOf } from "./library_shelf";

export type LibraryPlace = { at: "home" } | { at: "trash" } | { at: "item"; id: string };

function Row(props: {
  item: Artifact;
  place: LibraryPlace;
  nested?: boolean;
  detail?: string;
  onOpen?(): void;
}) {
  const { item, place, nested = false, detail } = props;
  const { spaceId, shelf, canWrite, open: openItem } = useLibrary();
  const unfolded = useOpenNotebooks(spaceId).includes(item.id);
  const [menuOpen, setMenuOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  const here = place.at === "item" && place.id === item.id;
  const name = titleOf(item);
  const folds = item.notebook && !detail && shelf.pagesIn(item.id).length > 0;
  const book = shelf.bookOf(item);
  return (
    <Text
      as="div"
      bare
      tone="chrome-muted"
      className={cn(
        "lib-item-row group/row relative flex min-w-0 items-center rounded-md transition-colors",
        nested && "ms-4.5",
        here ? "bg-row-active" : "hover:bg-row-hover",
      )}
    >
      <NavRow
        nested={nested}
        hover="fill"
        current={here}
        aria-label={name}
        onPointerEnter={() => prefetchLibraryArtifact(item)}
        onClick={() => {
          openItem(item);
          props.onOpen?.();
        }}
        className={cn(
          "min-w-0 flex-1 justify-start gap-2 bg-transparent hover:bg-transparent focus-visible:bg-transparent",
          nested ? "ms-0 px-2" : "px-1.5",
        )}
      >
        <span className="flex w-5 shrink-0 items-center justify-center">
          <ItemIcon item={item} />
        </span>
        <NavRowLabel
          bright={here}
          className={cn("min-w-0 group-hover/nav-row:text-inherit", nested && "text-meta")}
        >
          {name}
        </NavRowLabel>
        {book && isShared(book) && !isShared(item) ? <OnlyYouMark /> : null}
        {detail ? (
          <Text size="meta" tone="muted" className="ml-auto shrink-0">
            {detail}
          </Text>
        ) : null}
      </NavRow>
      <div className="flex shrink-0 items-center pr-1">
        <RowTools reveal={menuOpen || adding ? "always" : "hover"}>
          {item.notebook && canWrite ? (
            <DropdownMenu onOpenChange={setAdding}>
              <MenuTrigger iconOnly icon={Plus} label="New page in this notebook" />
              <DropdownMenuContent align="start">
                <NewPages place={{ notebookId: item.id }} />
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null}
          <RowActions label={`${name} actions`} onOpenChange={setMenuOpen}>
            <ItemMenu item={item} />
          </RowActions>
        </RowTools>
      </div>
      {folds ? (
        <Pressable
          wash="text"
          aria-label={`${unfolded ? "Collapse" : "Expand"} ${name}`}
          aria-expanded={unfolded}
          onClick={() => toggleNotebook(spaceId, item.id)}
          className="mr-0.5 flex size-6 shrink-0 items-center justify-center rounded opacity-60 hover:opacity-100 focus-visible:opacity-100"
        >
          <FoldChevron open={unfolded} />
        </Pressable>
      ) : null}
    </Text>
  );
}

type Drop = { id: string; into: boolean } | { shared: boolean };

const sameDrop = (a: Drop | null, b: Drop) => JSON.stringify(a) === JSON.stringify(b);

/** Dragging rows: onto a notebook, in front of another row, or onto Private or Shared. */
function useDragging() {
  const { shelf, canWrite, change } = useLibrary();
  const [lifted, setLifted] = useState<string | null>(null);
  const [drop, setDrop] = useState<Drop | null>(null);
  const held = shelf.find(lifted);
  const stop = () => {
    setLifted(null);
    setDrop(null);
  };
  const over = (event: DragEvent, next: Drop) => {
    if (!held) return;
    event.preventDefault();
    event.stopPropagation();
    if (!sameDrop(drop, next)) setDrop(next);
  };
  const land = (event: DragEvent, at: Drop) => {
    if (!held) return;
    event.preventDefault();
    event.stopPropagation();
    // Where it was let go, not the last row it passed over.
    if ("shared" in at) change(held, { shared: at.shared, notebookId: null });
    else if (at.id !== held.id) {
      const target = shelf.find(at.id);
      const book = target && shelf.bookOf(target);
      if (target && at.into) change(held, { notebookId: target.id });
      else if (target && book) change(held, { notebookId: book.id }, target);
      else if (target) change(held, { notebookId: null, shared: isShared(target) }, target);
    }
    stop();
  };
  const grip = (item: Artifact, row: ReactNode) => {
    const page = held && !held.notebook;
    const inBook = !!shelf.bookOf(item);
    // A notebook can't go into another one.
    const at: Drop | null =
      !page && inBook ? null : { id: item.id, into: !!page && !!item.notebook };
    const mark =
      drop && "id" in drop && drop.id === item.id && lifted !== item.id
        ? drop.into
          ? "into"
          : "before"
        : undefined;
    return (
      <LibraryDrop
        draggable={canWrite}
        drop={mark}
        lifted={lifted === item.id}
        onDragStart={(event) => {
          event.stopPropagation();
          event.dataTransfer.effectAllowed = "copyMove";
          event.dataTransfer.setData("application/x-misty-library", item.id);
          event.dataTransfer.setData("text/plain", titleOf(item));
          setLifted(item.id);
        }}
        onDragEnd={stop}
        onDragOver={(event) => {
          if (at) over(event, at);
        }}
        onDrop={(event) => {
          if (at) land(event, at);
        }}
      >
        {row}
      </LibraryDrop>
    );
  };
  return { drop, over, land, grip };
}

function Section(props: {
  name: string;
  shared: boolean;
  place: LibraryPlace;
  dragging: ReturnType<typeof useDragging>;
}) {
  const { name, shared, place, dragging } = props;
  const { spaceId, shelf, canWrite } = useLibrary();
  const open = !useFoldedSections(spaceId).includes(name);
  const unfolded = useOpenNotebooks(spaceId);
  const top = shelf.top.filter((item) => isShared(item) === shared);
  const { drop } = dragging;
  return (
    <LibraryDrop
      role="region"
      aria-label={name}
      className="pt-1.5"
      drop={drop && "shared" in drop && drop.shared === shared ? "into" : undefined}
      onDragOver={(event) => dragging.over(event, { shared })}
      onDrop={(event) => dragging.land(event, { shared })}
    >
      <NavGroupHeading
        name={name}
        collapsible={{ open, onToggle: () => toggleSection(spaceId, name) }}
      >
        {canWrite ? (
          <DropdownMenu>
            <MenuTrigger iconOnly icon={Plus} label={shared ? "New, shared" : "New, private"} />
            <DropdownMenuContent align="end">
              <NewAnything shared={shared} />
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </NavGroupHeading>
      {!open ? null : top.length ? (
        <NavList>
          {top.map((item) => {
            const inside = unfolded.includes(item.id) ? shelf.pagesIn(item.id) : [];
            return (
              <div key={item.id} className="flex flex-col">
                {dragging.grip(item, <Row item={item} place={place} />)}
                {inside.length ? (
                  <NavBranch under="glyph" className="[--branch-x:0.95rem]">
                    {inside.map((page) => (
                      <div key={page.id}>
                        {dragging.grip(page, <Row item={page} place={place} nested />)}
                      </div>
                    ))}
                  </NavBranch>
                ) : null}
              </div>
            );
          })}
        </NavList>
      ) : (
        <Text as="p" size="caption" tone="muted" className="px-2 py-1">
          Nothing here yet
        </Text>
      )}
    </LibraryDrop>
  );
}

export function LibrarySidebar({ place }: { place: LibraryPlace }) {
  const { shelf, favorites, openHome, openTrash } = useLibrary();
  const dragging = useDragging();
  const [query, setQuery] = useState("");
  const starred = favorites.flatMap((id) => shelf.find(id) ?? []);
  const whereOf = (item: Artifact) => {
    const book = shelf.bookOf(item);
    return book ? titleOf(book) : isShared(item) ? "Shared" : "Private";
  };
  const words = query.trim().toLocaleLowerCase();
  const found = words
    ? shelf.items.filter(
        (item) =>
          titleOf(item).toLocaleLowerCase().includes(words) ||
          kindName(item).toLocaleLowerCase().startsWith(words),
      )
    : null;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="px-(--ui-bar-inset) pb-1">
        <SearchField
          wide
          aria-label="Search the library"
          placeholder="Search"
          value={query}
          onChange={(event) => setQuery(event.target.value.slice(0, 2048))}
          onClear={() => setQuery("")}
        />
      </div>
      <nav
        aria-label="Library"
        className="misty-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-(--ui-bar-inset) pb-3"
      >
        {found ? (
          found.length ? (
            <NavList className="pt-1">
              {found.map((item) => (
                <Row
                  key={item.id}
                  item={item}
                  place={place}
                  detail={whereOf(item)}
                  onOpen={() => setQuery("")}
                />
              ))}
            </NavList>
          ) : (
            <EmptyState inline title="Nothing found" />
          )
        ) : (
          <>
            <NavList className="pt-1">
              <NavRow current={place.at === "home"} onClick={openHome}>
                <House />
                Home
              </NavRow>
            </NavList>
            {starred.length ? (
              <section aria-label="Favorites" className="pt-1.5">
                <NavGroupHeading name="Favorites" />
                <NavList>
                  {starred.map((item) => (
                    <Row
                      key={item.id}
                      item={item}
                      place={place}
                      detail={shelf.bookOf(item) ? whereOf(item) : undefined}
                    />
                  ))}
                </NavList>
              </section>
            ) : null}
            <Section name="Private" shared={false} place={place} dragging={dragging} />
            <Section name="Shared" shared place={place} dragging={dragging} />
          </>
        )}
      </nav>
      <div className="px-(--ui-bar-inset) py-1.5">
        <NavRow current={place.at === "trash"} onClick={openTrash}>
          <Trash2 />
          Trash
        </NavRow>
      </div>
    </div>
  );
}
