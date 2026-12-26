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
import { notify, useConfirmDelete, useTouch } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { useArtifactManage } from "@/features/spaces/artifacts/artifact_access";
import {
  announceArtifact,
  announceArtifactDeleted,
} from "@/features/spaces/artifacts/artifact_events";
import type { Artifact, ArtifactPlace } from "@/features/spaces/artifacts/artifact_types";
import { useLibraryUpload } from "@/features/spaces/artifacts/use_library_upload";
import { loadSpaceArtifacts } from "@/features/spaces/artifacts/use_space_artifacts";
import { spaceArtifactsPath } from "@/features/spaces/artifacts/artifacts_route";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { libraryItemPath } from "@/features/spaces/rooms/room_kinds";
import { useTaskPeople } from "@/features/spaces/tasks/TaskFace";
import { LibraryDialogs, type Asking } from "./LibraryDialogs";
import { toggleFavorite, unfoldNotebook, useFavorites } from "./library_memory";
import { startLibraryItem, type NewKind, type NewPlace } from "./library_new";
import { isShared, placeBefore, titleOf, useShelf, type Shelf } from "./library_shelf";

export interface PlaceChange {
  shared?: boolean;
  /** `null` takes it out of its notebook. */
  notebookId?: string | null;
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
  rename(item: Artifact): void;
  setIcon(item: Artifact, icon: string): void;
  star(item: Artifact): void;
  discard(item: Artifact): void;
  restore(item: Artifact): void;
  remove(item: Artifact): void;
  download(item: Artifact): void;
}

const LibraryContext = createContext<LibraryApi | null>(null);
export const useLibrary = () => useContext(LibraryContext)!;

const failure = (cause: unknown, fallback: string) =>
  notify({
    message: cause instanceof Error && cause.message ? cause.message : fallback,
    tone: "error",
  });

const plural = (count: number, one: string) => `${count} ${one}${count === 1 ? "" : "s"}`;

function opensAs(shelf: Shelf, shared: boolean, notebookId: string | null) {
  const book = shelf.find(notebookId);
  return shared && (!notebookId || (book ? isShared(book) : false));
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
    const from = item.notebook_id || null;
    const to = next.notebookId === undefined ? from : next.notebookId;
    const mine = item.created_by === shelf.me;
    const shared = next.shared ?? item.shared === true;
    const opens = opensAs(shelf, shared, to);
    if (!mine && opens !== isShared(item)) {
      notify({
        message: `Only the person who made ${titleOf(item)} can ${opens ? "share it" : "make it private"}.`,
      });
      return;
    }
    if (!sure && opens !== isShared(item)) {
      ask({
        item,
        opens,
        to: next.notebookId === undefined ? undefined : (shelf.find(to) ?? null),
        yes: () => change(item, next, before, true),
      });
      return;
    }
    const list = to ? shelf.pagesIn(to) : shelf.top;
    const position = before
      ? placeBefore(list, before, item.id)
      : to !== from
        ? Date.now() / 1000
        : undefined;
    if (to === from && shared === (item.shared === true) && position === undefined) return;
    if (to) unfoldNotebook(item.space_id, to);
    void place(
      shelf,
      item,
      {
        ...(to === from ? {} : { notebook_id: to ?? "" }),
        // Said outright, so the server never has to guess whether a move may open it.
        ...(mine ? { shared } : {}),
        ...(position === undefined ? {} : { position }),
      },
      {
        notebook_id: to ?? undefined,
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
  const touch = useTouch();
  const navigate = useNavigate();
  const go = (path: string) => (touch ? requestOpenRoute(path) : navigate(path));
  const manages = useArtifactManage(spaceId);
  const canWrite = useSpaceCan(spaceId, "artifacts.write");
  const favorites = useFavorites(shelf.me, spaceId);
  const people = useTaskPeople(spaceId);
  const spaceName = useSpacesStore(
    (state) => state.spaces.find((space) => space.id === spaceId)?.name ?? "this Space",
  );
  const [asking, setAsking] = useState<Asking | null>(null);
  const [renaming, setRenaming] = useState<Artifact | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const change = usePlacing(shelf, setAsking);
  const open = (item: Artifact, block?: string) => {
    const book = item.notebook ? item : shelf.bookOf(item);
    if (book) unfoldNotebook(spaceId, book.id);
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

  const api: LibraryApi = {
    spaceId,
    spaceName,
    shelf,
    loaded,
    error,
    retry,
    canWrite,
    favorites,
    manages,
    nameOf: (userId) =>
      userId === shelf.me
        ? "You"
        : (people.members.find((member) => member.user_id === userId)?.name ??
          "Someone in this Space"),
    open,
    openHome: () => go(spaceArtifactsPath(spaceId)),
    openTrash: () => go(`${spaceArtifactsPath(spaceId)}?trash=1`),
    start: (kind, where = {}) => {
      const { placeholder, making } = startLibraryItem(spaceId, kind, where);
      if (where.notebookId) unfoldNotebook(spaceId, where.notebookId);
      go(libraryItemPath(placeholder));
      making.catch((cause: unknown) => failure(cause, "That couldn't be made."));
    },
    upload: (where, newVersionOf) => void pick(newVersionOf, where),
    uploading: busy,
    change,
    rename: setRenaming,
    setIcon: (item, icon) => void place(shelf, item, { icon }, { icon }),
    star: (item) => toggleFavorite(shelf.me, spaceId, item.id),
    discard: (item) => void discard(item),
    restore: (item) => void restore(item),
    remove: (item) => void remove(item),
    download: (item) =>
      void artifactsAPI
        .download(spaceId, item)
        .catch((cause: unknown) => failure(cause, `${item.name} couldn't be downloaded.`)),
  };

  return (
    <LibraryContext.Provider value={api}>
      {children}
      <LibraryDialogs
        asking={asking}
        onAnswered={() => setAsking(null)}
        renaming={renaming}
        onRenamed={() => setRenaming(null)}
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
