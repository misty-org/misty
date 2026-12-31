import { useState, type DragEvent, type ReactNode } from "react";
import { ArrowUpDown, Library, Plus, Trash2 } from "lucide-react";
import {
  Badge,
  cn,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  LibraryDrop,
  MenuCheckItem,
  MenuTrigger,
  NavBranch,
  NavGroupHeading,
  NavList,
  NavRow,
  OnlyYouMark,
  NavRowEnd,
  NavRowFold,
  NavRowLabel,
  RowActions,
  RowTools,
  SearchField,
  Text,
} from "@misty/ui";
import { SidebarMigrationCard } from "@/features/migrations";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { docTypeMeta } from "@/features/spaces/artifacts/doc_types";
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

type SidebarSort = "manual" | "updated" | "name" | "type";
const SIDEBAR_SORT_KEY = "misty.library.sidebarSort";

function readSidebarSort(): SidebarSort {
  try {
    const val = localStorage.getItem(SIDEBAR_SORT_KEY);
    if (val === "updated" || val === "name" || val === "type") return val;
  } catch {
    // ignore
  }
  return "manual";
}

function sortTreeItems(items: Artifact[], sort: SidebarSort): Artifact[] {
  if (sort === "manual") return items;
  const copy = [...items];
  if (sort === "updated") {
    copy.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  } else if (sort === "name") {
    copy.sort((a, b) => titleOf(a).localeCompare(titleOf(b)));
  } else if (sort === "type") {
    copy.sort(
      (a, b) => kindName(a).localeCompare(kindName(b)) || titleOf(a).localeCompare(titleOf(b)),
    );
  }
  return copy;
}

function Row(props: {
  item: Artifact;
  place: LibraryPlace;
  nested?: boolean;
  depth?: number;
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
  const children = shelf.childrenOf(item.id);
  const folds = !detail && children.length > 0;
  const parent = shelf.parentOf(item);
  const typed = docTypeMeta(item.doc_type);
  return (
    <Text
      as="div"
      bare
      tone="chrome-muted"
      style={
        props.depth ? { marginInlineStart: `${Math.min(props.depth, 8) * 1.375}rem` } : undefined
      }
      className={cn(
        "lib-item-row group/row relative flex min-w-0 items-center rounded-md transition-colors",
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
        className="w-auto min-w-0 flex-initial justify-start gap-2 ms-0 px-1.5 bg-transparent after:absolute after:inset-0 after:rounded-md after:content-[''] hover:bg-transparent focus-visible:bg-transparent"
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
      </NavRow>
      {folds ? (
        <NavRowFold name={name} open={unfolded} onToggle={() => toggleNotebook(spaceId, item.id)} />
      ) : null}
      {typed ? <Badge variant="outline">{typed.shortLabel}</Badge> : null}
      {parent && isShared(parent) && !isShared(item) ? <OnlyYouMark /> : null}
      <NavRowEnd>
        {detail ? (
          <Text size="meta" tone="muted" className="shrink-0">
            {detail}
          </Text>
        ) : null}
      </NavRowEnd>
      <div className="relative flex shrink-0 items-center pr-1">
        <RowTools reveal={menuOpen || adding ? "always" : folds ? "hold" : "hover"}>
          {canWrite ? (
            <DropdownMenu onOpenChange={setAdding}>
              <MenuTrigger
                iconOnly
                icon={Plus}
                label={item.notebook ? "New page in this notebook" : "New nested document"}
              />
              <DropdownMenuContent align="start">
                <NewPages
                  place={item.notebook ? { notebookId: item.id } : { parentArtifactId: item.id }}
                />
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null}
          <RowActions label={`${name} actions`} onOpenChange={setMenuOpen}>
            <ItemMenu item={item} />
          </RowActions>
        </RowTools>
      </div>
    </Text>
  );
}

type Drop = { id: string; into: boolean } | { shared: boolean };

const sameDrop = (a: Drop | null, b: Drop) => JSON.stringify(a) === JSON.stringify(b);

/** Dragging rows: nest onto any non-descendant document/notebook, reorder, or drop onto Private/Shared. */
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
    if ("shared" in at) {
      change(held, { shared: at.shared, notebookId: null, parentArtifactId: null });
    } else if (at.id !== held.id && !shelf.isDescendant(at.id, held.id)) {
      const target = shelf.find(at.id);
      const targetParent = target && shelf.parentOf(target);
      if (target && at.into) {
        if (target.notebook && !held.notebook) {
          change(held, { notebookId: target.id, parentArtifactId: null });
        } else {
          change(held, { parentArtifactId: target.id, notebookId: null });
        }
      } else if (target && targetParent) {
        if (targetParent.notebook && !held.notebook) {
          change(held, { notebookId: targetParent.id, parentArtifactId: null }, target);
        } else {
          change(held, { parentArtifactId: targetParent.id, notebookId: null }, target);
        }
      } else if (target) {
        change(
          held,
          { notebookId: null, parentArtifactId: null, shared: isShared(target) },
          target,
        );
      }
    }
    stop();
  };
  const grip = (item: Artifact, row: ReactNode) => {
    const canDropInto = Boolean(
      held && held.id !== item.id && !shelf.isDescendant(item.id, held.id),
    );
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
          if (!canDropInto) return;
          const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
          const relY = (event.clientY - box.top) / Math.max(1, box.height);
          // Top 28% reorders before target; middle/bottom nests inside target.
          over(event, { id: item.id, into: relY >= 0.28 });
        }}
        onDrop={(event) => {
          if (!canDropInto) return;
          const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
          const relY = (event.clientY - box.top) / Math.max(1, box.height);
          land(event, { id: item.id, into: relY >= 0.28 });
        }}
      >
        {row}
      </LibraryDrop>
    );
  };
  return { drop, over, land, grip };
}

/** The rows of one level. They are a branch's direct children, so each gets its own curve. */
function treeRows(props: {
  shelf: ReturnType<typeof useLibrary>["shelf"];
  items: Artifact[];
  place: LibraryPlace;
  dragging: ReturnType<typeof useDragging>;
  sort: SidebarSort;
  unfolded: string[];
  depth: number;
}) {
  const { shelf, items, place, dragging, sort, unfolded, depth } = props;
  return sortTreeItems(items, sort).map((item) => {
    const children = depth < 12 && unfolded.includes(item.id) ? shelf.childrenOf(item.id) : [];
    return (
      <div key={item.id} className="flex flex-col">
        {dragging.grip(item, <Row item={item} place={place} nested={depth > 0} depth={depth} />)}
        {children.length ? (
          <NavBranch
            under="glyph"
            depth={Math.min(depth, 7)}
            className="[--nav-branch-reach:0.3125rem]! [--nav-branch-step:1.375rem]! [--nav-branch-x:1rem]!"
          >
            {treeRows({ ...props, items: children, depth: depth + 1 })}
          </NavBranch>
        ) : null}
      </div>
    );
  });
}

function Section(props: {
  name: string;
  shared: boolean;
  place: LibraryPlace;
  dragging: ReturnType<typeof useDragging>;
  sort: SidebarSort;
}) {
  const { name, shared, place, dragging, sort } = props;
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
          {treeRows({ shelf, items: top, place, dragging, sort, unfolded, depth: 0 })}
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
  const [sort, setSort] = useState<SidebarSort>(readSidebarSort);
  const changeSort = (next: SidebarSort) => {
    setSort(next);
    try {
      localStorage.setItem(SIDEBAR_SORT_KEY, next);
    } catch {
      // ignore
    }
  };
  const starred = favorites.flatMap((id) => shelf.find(id) ?? []);
  const whereOf = (item: Artifact) => {
    const parent = shelf.parentOf(item);
    return parent ? titleOf(parent) : isShared(item) ? "Shared" : "Private";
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
      <div className="flex items-center gap-1 px-(--ui-bar-inset) pt-(--ui-bar-inset) pb-1">
        <SearchField
          wide
          aria-label="Search the library"
          placeholder="Search"
          value={query}
          onChange={(event) => setQuery(event.target.value.slice(0, 2048))}
          onClear={() => setQuery("")}
        />
        <DropdownMenu>
          <MenuTrigger iconOnly icon={ArrowUpDown} label="Sort library tree" />
          <DropdownMenuContent align="end">
            {(
              [
                ["manual", "Manual order"],
                ["updated", "Recently updated"],
                ["name", "Name (A–Z)"],
                ["type", "Document type"],
              ] as const
            ).map(([value, label]) => (
              <MenuCheckItem
                key={value}
                label={label}
                checked={sort === value}
                closeOnSelect
                onCheckedChange={() => changeSort(value)}
              />
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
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
                <Library />
                Library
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
                      detail={shelf.parentOf(item) ? whereOf(item) : undefined}
                    />
                  ))}
                </NavList>
              </section>
            ) : null}
            <Section name="Private" shared={false} place={place} dragging={dragging} sort={sort} />
            <Section name="Shared" shared place={place} dragging={dragging} sort={sort} />
          </>
        )}
      </nav>
      <div className="px-(--ui-bar-inset) py-1.5">
        <NavRow current={place.at === "trash"} onClick={openTrash}>
          <Trash2 />
          Trash
        </NavRow>
      </div>
      <SidebarMigrationCard surface="library" />
    </div>
  );
}
