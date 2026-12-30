import {
  createContext,
  useContext,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { useNavigate } from "react-router-dom";
import { notify, useConfirmDelete } from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { useArtifactManage } from "@/features/spaces/artifacts/artifact_access";
import {
  announceArtifact,
  announceArtifactDeleted,
} from "@/features/spaces/artifacts/artifact_events";
import type {
  Artifact,
  ArtifactDocType,
  ArtifactPlace,
} from "@/features/spaces/artifacts/artifact_types";
import { useLibraryUpload } from "@/features/spaces/artifacts/use_library_upload";
import { loadSpaceArtifacts } from "@/features/spaces/artifacts/use_space_artifacts";
import { spaceArtifactsPath } from "@/features/spaces/artifacts/artifacts_route";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { libraryItemPath } from "@/features/spaces/rooms/room_kinds";
import { useTaskPeople } from "@/features/spaces/tasks/TaskFace";
import { LibraryDialogs, type Asking } from "./LibraryDialogs";
import { LibraryDiskSyncDialog } from "./LibraryDiskSyncDialog";
import { toggleFavorite, unfoldNotebook, useFavorites } from "./library_memory";
import { startLibraryItem, type NewKind, type NewPlace } from "./library_new";
import { isShared, placeBefore, titleOf, useShelf, type Shelf } from "./library_shelf";

export interface PlaceChange {
  shared?: boolean;
  /** `null` takes it out of its notebook. */
  notebookId?: string | null;
  /** `null` un-nests it from its parent document. */
  parentArtifactId?: string | null;
  docType?: ArtifactDocType | "";
  taskId?: string | null;
}

export interface LibraryApi {
  spaceId: string;
  spaceName: string;
  shelf: Shelf;
  loaded: boolean;
  error: string;
  retry(): void;
  canWrite: boolean;
  favorites: string[];
  /** Whether this person may put it in Trash. */
  manages(item: Pick<Artifact, "created_by">): boolean;
  nameOf(userId: string): string;
  open(item: Artifact, block?: string): void;
  openHome(): void;
  openTrash(): void;
  start(kind: NewKind, place?: NewPlace): void;
  upload(place?: NewPlace, newVersionOf?: Artifact): void;
  uploading: boolean;
  /** Moves something or changes who can see it. When that opens or closes it to others, it asks. */
  change(item: Artifact, next: PlaceChange, before?: Artifact): void;
  setDocType(item: Artifact, docType: ArtifactDocType | ""): void;
  rename(item: Artifact): void;
  setIcon(item: Artifact, icon: string): void;
  star(item: Artifact): void;
  discard(item: Artifact): void;
  bulkDiscard(items: Artifact[]): void;
  restore(item: Artifact): void;
  remove(item: Artifact): void;
  download(item: Artifact): void;
  openDiskMirror(artifactIds?: string[]): void;
}

const LibraryContext = createContext<LibraryApi | null>(null);
export const useLibrary = () => useContext(LibraryContext)!;

const failure = (cause: unknown, fallback: string) =>
  notify({
    message: cause instanceof Error && cause.message ? cause.message : fallback,
    tone: "error",
  });

const plural = (count: number, one: string) => `${count} ${one}${count === 1 ? "" : "s"}`;

function opensAs(
  shelf: Shelf,
  shared: boolean,
  notebookId: string | null,
  parentArtifactId: string | null = null,
) {
  const book = shelf.find(notebookId);
  const parent = shelf.find(parentArtifactId);
  return (
    shared &&
    (!notebookId || (book ? isShared(book) : false)) &&
    (!parentArtifactId || (parent ? isShared(parent) : false))
  );
}

/** Shows a change right away and takes it back when the server says no. */
async function place(
  shelf: Shelf,
  item: Artifact,
  patch: ArtifactPlace,
  shown: Partial<Artifact>,
): Promise<void> {
  const next = { ...item, ...shown };
  const pages = item.notebook && next.open !== item.open ? shelf.pagesIn(item.id) : [];
  announceArtifact(next);
  for (const page of pages)
    announceArtifact({ ...page, open: page.shared === true && next.open === true });
  try {
    announceArtifact(await artifactsAPI.place(item.space_id, item.id, patch));
    if (pages.length) void loadSpaceArtifacts(item.space_id, true);
  } catch (cause) {
    announceArtifact(item);
    for (const page of pages) announceArtifact(page);
    failure(cause, `${titleOf(item)} couldn't be changed.`);
  }
}

function usePlacing(shelf: Shelf, ask: (asking: Asking) => void) {
  const change = (item: Artifact, next: PlaceChange, before?: Artifact, sure = false) => {
    const fromBook = item.notebook_id || null;
    const toBook = next.notebookId === undefined ? fromBook : next.notebookId;
    const fromParent = item.parent_artifact_id || null;
    const toParent = next.parentArtifactId === undefined ? fromParent : next.parentArtifactId;
    if (toParent && shelf.isDescendant(toParent, item.id)) {
      notify({ message: "A document can't be nested inside itself.", tone: "error" });
      return;
    }
    const mine = item.created_by === shelf.me;
    const shared = next.shared ?? item.shared === true;
    const opens = opensAs(shelf, shared, toBook, toParent);
    if (!mine && opens !== isShared(item)) {
      notify({
        message: `Only the person who made ${titleOf(item)} can ${opens ? "share it" : "make it private"}.`,
      });
      return;
    }
    if (!sure && opens !== isShared(item)) {
      const containerId = toParent ?? toBook;
      ask({
        item,
        opens,
        to:
          next.parentArtifactId === undefined && next.notebookId === undefined
            ? undefined
            : (shelf.find(containerId) ?? null),
        yes: () => change(item, next, before, true),
      });
      return;
    }
    const container = toParent ?? toBook;
    const fromContainer = fromParent ?? fromBook;
    const list = container ? shelf.childrenOf(container) : shelf.top;
    const position = before
      ? placeBefore(list, before, item.id)
      : container !== fromContainer
        ? Date.now() / 1000
        : undefined;
    if (
      toBook === fromBook &&
      toParent === fromParent &&
      shared === (item.shared === true) &&
      position === undefined &&
      next.docType === undefined &&
      next.taskId === undefined
    )
      return;
    if (container) unfoldNotebook(item.space_id, container);
    void place(
      shelf,
      item,
      {
        ...(toBook === fromBook ? {} : { notebook_id: toBook ?? "" }),
        ...(toParent === fromParent ? {} : { parent_artifact_id: toParent ?? "" }),
        ...(next.docType === undefined ? {} : { doc_type: next.docType }),
        ...(next.taskId === undefined ? {} : { task_id: next.taskId ?? "" }),
        // Said outright, so the server never has to guess whether a move may open it.
        ...(mine ? { shared } : {}),
        ...(position === undefined ? {} : { position }),
      },
      {
        notebook_id: toBook ?? undefined,
        parent_artifact_id: toParent ?? undefined,
        ...(next.docType === undefined ? {} : { doc_type: next.docType }),
        ...(next.taskId === undefined ? {} : { task_id: next.taskId ?? undefined }),
        shared,
        open: opens,
        ...(position === undefined ? {} : { position }),
      },
    );
  };
  return change;
}

export function LibraryProvider({ spaceId, children }: { spaceId: string; children: ReactNode }) {
  const { shelf, loaded, error, retry } = useShelf(spaceId);
  const navigate = useNavigate();
  const go = (path: string) => navigate(path);
  const manages = useArtifactManage(spaceId);
  const canWrite = useSpaceCan(spaceId, "artifacts.write");
  const favorites = useFavorites(shelf.me, spaceId);
  const people = useTaskPeople(spaceId);
  const spaceName = useSpacesStore(
    (state) => state.spaces.find((space) => space.id === spaceId)?.name ?? "this Space",
  );
  const [asking, setAsking] = useState<Asking | null>(null);
  const [renaming, setRenaming] = useState<Artifact | null>(null);
  const [diskMirror, setDiskMirror] = useState<{ open: boolean; artifactIds?: string[] }>({
    open: false,
  });
  const { confirm, dialog } = useConfirmDelete();
  const change = usePlacing(shelf, setAsking);
  const open = (item: Artifact, block?: string) => {
    for (const anc of shelf.ancestorsOf(item)) unfoldNotebook(spaceId, anc.id);
    if (item.notebook) unfoldNotebook(spaceId, item.id);
    go(`${libraryItemPath(item)}${block ? `#block=${encodeURIComponent(block)}` : ""}`);
  };
  const { pick, busy } = useLibraryUpload(spaceId, (saved) => open(saved));

  const restore = async (item: Artifact) => {
    try {
      announceArtifact(await artifactsAPI.setTrashed(spaceId, item.id, false));
      if (item.notebook) await loadSpaceArtifacts(spaceId, true);
    } catch (cause) {
      failure(cause, `${titleOf(item)} couldn't be restored.`);
    }
  };

  const discard = async (item: Artifact) => {
    const pages = item.notebook ? shelf.pagesIn(item.id).length : 0;
    try {
      announceArtifact(await artifactsAPI.setTrashed(spaceId, item.id, true));
      notify({
        message: `${titleOf(item)} moved to Trash${pages ? ` with ${plural(pages, "page")}` : ""}.`,
        action: { label: "Undo", onSelect: () => void restore(item) },
      });
    } catch (cause) {
      failure(cause, `${titleOf(item)} couldn't be moved to Trash.`);
    }
  };

  const remove = async (item: Artifact) => {
    const done = await confirm({
      title: `Delete "${titleOf(item)}" for good?`,
      what: `It ${item.notebook ? "and the pages in it are" : "is"} deleted for everyone, with every version. This can't be undone.`,
      onConfirm: () => artifactsAPI.remove(spaceId, item.id),
    });
    if (done) announceArtifactDeleted(spaceId, item.id);
  };

  const actionsRef = useRef({
    go,
    pick,
    open,
    manages,
    change,
    discard,
    restore,
    remove,
    people,
    shelf,
  });
  actionsRef.current = {
    go,
    pick,
    open,
    manages,
    change,
    discard,
    restore,
    remove,
    people,
    shelf,
  };

  const api = useMemo<LibraryApi>(
    () => ({
      spaceId,
      spaceName,
      shelf,
      loaded,
      error,
      retry,
      canWrite,
      favorites,
      manages: (item) => actionsRef.current.manages(item),
      nameOf: (userId) =>
        userId === actionsRef.current.shelf.me
          ? "You"
          : (actionsRef.current.people.members.find((member) => member.user_id === userId)?.name ??
            "Someone in this Space"),
      open: (item, options) => actionsRef.current.open(item, options),
      openHome: () => actionsRef.current.go(spaceArtifactsPath(spaceId)),
      openTrash: () => actionsRef.current.go(`${spaceArtifactsPath(spaceId)}?trash=1`),
      start: (kind, where = {}) => {
        const { placeholder, making } = startLibraryItem(spaceId, kind, where);
        if (where.notebookId) unfoldNotebook(spaceId, where.notebookId);
        if (where.parentArtifactId) unfoldNotebook(spaceId, where.parentArtifactId);
        actionsRef.current.go(libraryItemPath(placeholder));
        making.catch((cause: unknown) => failure(cause, "That couldn't be made."));
      },
      upload: (where, newVersionOf) => void actionsRef.current.pick(newVersionOf, where),
      uploading: busy,
      change: (item, next, label) => actionsRef.current.change(item, next, label),
      setDocType: (item, docType) =>
        void place(actionsRef.current.shelf, item, { doc_type: docType }, { doc_type: docType }),
      rename: setRenaming,
      setIcon: (item, icon) => void place(actionsRef.current.shelf, item, { icon }, { icon }),
      star: (item) => toggleFavorite(actionsRef.current.shelf.me, spaceId, item.id),
      discard: (item) => void actionsRef.current.discard(item),
      bulkDiscard: (items) => {
        void (async () => {
          const trashed: Artifact[] = [];
          for (const item of items) {
            if (!actionsRef.current.manages(item)) continue;
            try {
              announceArtifact(await artifactsAPI.setTrashed(spaceId, item.id, true));
              trashed.push(item);
            } catch (cause) {
              failure(cause, `${titleOf(item)} couldn't be moved to Trash.`);
            }
          }
          if (trashed.length) {
            notify({
              message: `Moved ${plural(trashed.length, "item")} to Trash.`,
              action: {
                label: "Undo",
                onSelect: () => {
                  for (const item of trashed) void actionsRef.current.restore(item);
                },
              },
            });
          }
        })();
      },
      restore: (item) => void actionsRef.current.restore(item),
      remove: (item) => void actionsRef.current.remove(item),
      download: (item) =>
        void artifactsAPI
          .download(spaceId, item)
          .catch((cause: unknown) => failure(cause, `${item.name} couldn't be downloaded.`)),
      openDiskMirror: (artifactIds) => setDiskMirror({ open: true, artifactIds }),
    }),
    [spaceId, spaceName, shelf, loaded, error, retry, canWrite, favorites, busy],
  );

  return (
    <LibraryContext.Provider value={api}>
      {children}
      <LibraryDialogs
        asking={asking}
        onAnswered={() => setAsking(null)}
        renaming={renaming}
        onRenamed={() => setRenaming(null)}
      />
      <LibraryDiskSyncDialog
        open={diskMirror.open}
        spaceId={spaceId}
        artifactIds={diskMirror.artifactIds}
        onClose={() => setDiskMirror({ open: false })}
      />
      {dialog}
    </LibraryContext.Provider>
  );
}

/* ---------- What an open page puts in the bar and beside itself ---------- */

export type LibraryPanel = "details" | "comments" | "history";

export interface LibraryChrome {
  /** Where the open page shows its tools: who is here, comments, history. */
  bar: HTMLElement | null;
  side: HTMLElement | null;
  panel: LibraryPanel | null;
  setPanel(panel: LibraryPanel | null): void;
  /** More rows for the page's menu. */
  menu: RefObject<(() => ReactNode) | null>;
}

const ChromeContext = createContext<LibraryChrome | null>(null);
export const LibraryChromeProvider = ChromeContext.Provider;
/** Absent on a phone, where a page has a bar of its own. */
export const useLibraryChrome = () => useContext(ChromeContext);

export function useChromeState(itemId: string) {
  const [bar, setBar] = useState<HTMLElement | null>(null);
  const [side, setSide] = useState<HTMLElement | null>(null);
  const [open, setOpen] = useState<{ item: string; panel: LibraryPanel } | null>(null);
  const menu = useRef<(() => ReactNode) | null>(null);
  const panel = open?.item === itemId ? open.panel : null;
  const chrome = useMemo<LibraryChrome>(
    () => ({
      bar,
      side,
      panel,
      setPanel: (next) => setOpen(next && { item: itemId, panel: next }),
      menu,
    }),
    [bar, side, panel, itemId],
  );
  return { chrome, setBar, setSide };
}
