import { useState, type DragEvent, type ReactNode } from "react";
import { ArrowUpDown, Library, Plus, Trash2 } from "lucide-react";
import {
  Badge,
  cn,
  DropdownMenu,
  DropdownMenuContent,
  LibraryDrop,
  MenuCheckItem,
  MenuTrigger,
  NavBranch,
  NavGroupHeading,
  NavList,
  NavRow,
  NavRowCount,
  NavRowEnd,
  NavRowFold,
  NavRowLabel,
  OnlyYouMark,
  PaneLoading,
  Pressable,
  RowActions,
  RowItem,
  RowTools,
  Separator,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { docTypeMeta } from "@/features/spaces/artifacts/docTypes";
import { prefetchLibraryArtifact } from "./libraryWarmup";
import { useLibrary } from "./LibraryProvider";
import { ItemIcon, ItemMenu, NewAnything, NewPages } from "./LibraryMenus";
import {
  toggleNotebook,
  toggleSection,
  useFoldedSections,
  useOpenNotebooks,
} from "./libraryMemory";
import { isShared, kindName, titleOf } from "./libraryShelf";

export type LibraryPlace = { at: "home" } | { at: "trash" } | { at: "item"; id: string };

type SidebarSort = "manual" | "updated" | "name" | "type";
const SIDEBAR_SORT_KEY = "misty.library.sidebarSort";
const DEEPEST_DEPTH = 6;

function rowIndent(depth: number) {
  if (depth <= 0) return undefined;
  return {
    marginInlineStart: `calc(${Math.min(depth, DEEPEST_DEPTH)} * (var(--ui-icon) + var(--ui-row-gap)))`,
  };
}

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
  const { item, place, nested = false, depth = 0, detail } = props;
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
    <RowItem
      hover="row"
      tone="chrome"
      selected={here}
      style={rowIndent(depth)}
      className="lib-item-row group/nav-row"
    >
      <Pressable
        type="button"
        aria-current={here ? "page" : undefined}
        aria-label={name}
        onPointerEnter={() => prefetchLibraryArtifact(item)}
        onClick={() => {
          openItem(item);
          props.onOpen?.();
        }}
        className="flex min-w-0 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
      >
        <span className="flex shrink-0 items-center justify-center">
          <ItemIcon item={item} />
        </span>
        <NavRowLabel bright={here} className={cn("min-w-0", nested && "text-meta")}>
          {name}
        </NavRowLabel>
      </Pressable>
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
      <div className="relative flex shrink-0 items-center justify-end gap-0.5">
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
    </RowItem>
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
          <NavBranch under="glyph" depth={Math.min(depth, DEEPEST_DEPTH - 1)}>
            {treeRows({ ...props, items: children, depth: depth + 1 })}
          </NavBranch>
        ) : null}
      </div>
    );
  });
}

function Section(props: {
  name: string;
  emptyHint: string;
  shared: boolean;
  place: LibraryPlace;
  dragging: ReturnType<typeof useDragging>;
  sort: SidebarSort;
}) {
  const { name, emptyHint, shared, place, dragging, sort } = props;
  const { spaceId, shelf, canWrite } = useLibrary();
  const open = !useFoldedSections(spaceId).includes(name);
  const unfolded = useOpenNotebooks(spaceId);
  const top = shelf.top.filter((item) => isShared(item) === shared);
  const { drop } = dragging;
  return (
    <LibraryDrop
      role="region"
      aria-label={name}
      className="flex flex-col gap-0.5"
      drop={drop && "shared" in drop && drop.shared === shared ? "into" : undefined}
      onDragOver={(event) => dragging.over(event, { shared })}
      onDrop={(event) => dragging.land(event, { shared })}
    >
      <NavGroupHeading
        name={name}
        count={top.length}
        collapsible={{ open, onToggle: () => toggleSection(spaceId, name) }}
        className="px-(--ui-row-inset) opacity-70"
      >
        {canWrite ? (
          <RowTools reveal="always">
            <DropdownMenu>
              <MenuTrigger iconOnly icon={Plus} label={shared ? "New, shared" : "New, private"} />
              <DropdownMenuContent align="end">
                <NewAnything shared={shared} />
              </DropdownMenuContent>
            </DropdownMenu>
          </RowTools>
        ) : null}
      </NavGroupHeading>
      {!open ? null : top.length ? (
        <NavList>
          {treeRows({ shelf, items: top, place, dragging, sort, unfolded, depth: 0 })}
        </NavList>
      ) : (
        <Text as="p" size="caption" tone="muted" className="px-(--ui-row-inset) py-1">
          {emptyHint}
        </Text>
      )}
    </LibraryDrop>
  );
}

export function LibrarySidebar({ place }: { place: LibraryPlace }) {
  const { spaceName, shelf, loaded, error, favorites, openHome, openTrash } = useLibrary();
  const dragging = useDragging();
  const [sort, setSort] = useState<SidebarSort>(readSidebarSort);
  const [sortMenuOpen, setSortMenuOpen] = useState(false);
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
  return (
    <div data-slot="library-sidebar" className="flex h-full min-h-0 flex-1 flex-col">
      <div className="shrink-0 px-2 py-(--ui-bar-inset)">
        <NavList>
          <RowItem
            hover="row"
            tone="chrome"
            selected={place.at === "home"}
            className="group/nav-row"
          >
            <Pressable
              type="button"
              aria-current={place.at === "home" ? "page" : undefined}
              className="flex min-w-0 flex-1 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
              onClick={openHome}
            >
              <span className="flex shrink-0 items-center justify-center">
                <Library aria-hidden="true" />
              </span>
              <NavRowLabel bright={place.at === "home"} className="min-w-0 flex-1">
                All items
              </NavRowLabel>
            </Pressable>
            <NavRowEnd>
              {loaded && shelf.top.length > 0 ? <NavRowCount count={shelf.top.length} /> : null}
            </NavRowEnd>
            {loaded ? (
              <div className="relative flex shrink-0 items-center justify-end">
                <RowTools reveal={sortMenuOpen ? "always" : "hover"}>
                  <DropdownMenu onOpenChange={setSortMenuOpen}>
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
                </RowTools>
              </div>
            ) : null}
          </RowItem>
        </NavList>
      </div>
      <Separator />
      <nav
        aria-label="Library"
        className="misty-scrollbar-rounded flex min-h-0 flex-1 flex-col gap-3 overflow-x-hidden overflow-y-auto px-2 pt-(--ui-bar-inset) pb-2"
      >
        {!loaded && error ? (
          <Surface
            tone="card"
            edge="hairline"
            radius="md"
            className="flex flex-col gap-1 px-2.5 py-2"
          >
            <Text size="meta" weight="medium">
              Library offline
            </Text>
            <Text size="caption" tone="muted" wrap>
              Items will load once this Space reconnects.
            </Text>
          </Surface>
        ) : !loaded ? (
          <PaneLoading inline label="Loading the library" />
        ) : (
          <>
            {starred.length ? (
              <section aria-label="Favorites" className="flex flex-col gap-0.5">
                <NavGroupHeading
                  name="Favorites"
                  count={starred.length}
                  className="px-(--ui-row-inset) opacity-70"
                />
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
            <Section
              name="Private"
              emptyHint="Only you"
              shared={false}
              place={place}
              dragging={dragging}
              sort={sort}
            />
            <Section
              name="Shared"
              emptyHint={`Everyone in ${spaceName}`}
              shared
              place={place}
              dragging={dragging}
              sort={sort}
            />
          </>
        )}
      </nav>
      <Separator />
      <div className="shrink-0 px-2 py-(--ui-bar-inset)">
        <NavList>
          <NavRow compact current={place.at === "trash"} onClick={openTrash}>
            <Trash2 aria-hidden="true" />
            <NavRowLabel className="flex-1">Trash</NavRowLabel>
          </NavRow>
        </NavList>
      </div>
    </div>
  );
}
