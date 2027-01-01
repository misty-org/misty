import {
  FormFactorProvider,
  LibraryFileBlock,
  LibraryItemIcon,
  NoticeViewport,
} from "@misty-ui/desktop";
import { PageEditor, refreshAssets, type PageApi, type PageHost } from "@misty-ui/desktop/page";
import { emojiName, searchEmoji, type EmojiData } from "@misty/core/emoji/emojiCatalog";
import { loadEmojiData } from "@misty/core/emoji/loadEmoji";
import { yUndoPluginKey } from "@tiptap/y-tiptap";
import { Lock } from "lucide-react";
import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import * as Y from "yjs";
import { emojiCategories } from "@/features/spaces/chat/emoji/emojiCategories";
import { blocksOf, markPlaced, reconcileNotebook } from "@/features/spaces/note/notebookBlocks";
import { loadNote, noteMeta, saveNote } from "@/features/spaces/note/noteCodec";
import { noteItems } from "@/features/spaces/note/noteItems";
import { noteMath } from "@/features/spaces/note/noteMath";
import {
  keepFile,
  makeNew,
  makeSaver,
  readAsset,
  tell,
  type Board,
  type Listed,
  type Opening,
} from "./bridge";
import type { LiveBoard } from "./live";

const SCHEME = "misty-artifact:";
/** Changes that open the file are not the person's, so they are neither saved nor undone. */
const OPENING = "opening";
/** The most emoji a search shows. */
const mostFound = 120;

const LibraryContext = createContext<Listed[]>([]);
const openItem = (id: string) => tell({ type: "file", id });
const onlyYou = <Lock className="size-3.5 text-cream-muted" role="img" aria-label="Only you" />;

/** Something of the Library on the page. What this person can't open leaves no trace. */
function Shown({ id }: { id: string }) {
  const item = useContext(LibraryContext).find((other) => other.id === id);
  if (!item) return null;
  return (
    <LibraryFileBlock
      title={item.title}
      icon={<LibraryItemIcon kind={item.kind} icon={item.icon} />}
      mark={item.onlyYou ? onlyYou : undefined}
      onOpen={() => openItem(id)}
    />
  );
}

/** A notebook's pages that its own page has no block for, such as this person's private ones. */
function OtherPages({ doc, notebook }: { doc: Y.Doc; notebook: string }) {
  const library = useContext(LibraryContext);
  const [, look] = useState(0);
  useEffect(() => {
    const changed = () => look((count) => count + 1);
    doc.on("update", changed);
    return () => doc.off("update", changed);
  }, [doc]);
  const there = blocksOf(doc);
  const pages = library.filter((item) => item.notebookId === notebook && !there.has(item.id));
  return pages.length ? (
    <div className="grid pb-3">
      {pages.map(({ id }) => (
        <Shown key={id} id={id} />
      ))}
    </div>
  ) : null;
}

function useEmoji(): PageHost["emoji"] {
  const [all, setAll] = useState<EmojiData>();
  useEffect(() => void loadEmojiData().then(setAll, () => undefined), []);
  return useMemo(
    () => ({
      sections: all ? emojiCategories(all, 0) : [],
      search: (query) =>
        all
          ? searchEmoji(all, query, [])
              .slice(0, mostFound)
              .map((found) => ({ emoji: found.surrogates, name: emojiName(found) }))
          : [],
    }),
    [all],
  );
}

export function PageBoard({
  opening,
  live,
  onBoard,
}: {
  opening: Opening;
  live: LiveBoard | null;
  onBoard: (board: Board) => void;
}) {
  const doc = useMemo(() => {
    if (live) return live.room.doc;
    const made = new Y.Doc();
    made.transact(() => loadNote(made, opening.text), OPENING);
    return made;
  }, [live, opening]);
  const [library, setLibrary] = useState(opening.library);
  const [icon, setIcon] = useState(opening.icon);
  const [store] = useState(() => noteItems(opening.id));
  const page = useRef<PageApi>(null);
  const assets = useRef(new Map<string, string | null>());
  const emoji = useEmoji();

  useLayoutEffect(() => {
    store.set(
      library.map((item) => ({
        id: item.id,
        title: item.title,
        icon: <LibraryItemIcon kind={item.kind} icon={item.icon} />,
      })),
      true,
    );
  }, [library, store]);

  useEffect(() => {
    const undoing = () => {
      const editor = page.current?.editor;
      return (
        editor &&
        (yUndoPluginKey.getState(editor.state) as { undoManager?: Y.UndoManager } | undefined)
          ?.undoManager
      );
    };
    const saver = makeSaver(() => saveNote(doc));
    saver.start();
    let title = String(noteMeta(doc).get("title") ?? "");
    let told = "";
    // The editor tidies a page as it opens it. That is nobody's edit.
    let touched = false;
    const touch = () => {
      if (touched) return;
      touched = true;
      undoing()?.clear();
      saver.start();
    };
    const touches = ["pointerdown", "keydown", "beforeinput"] as const;
    for (const kind of touches) document.addEventListener(kind, touch, true);
    const changed = (_update?: Uint8Array, from?: unknown) => {
      // What someone else changed is theirs to save.
      if (!touched || live?.isTheirs(from)) return;
      if (opening.editable) saver.changed();
      const now = String(noteMeta(doc).get("title") ?? "").trim();
      if (now && now !== title) tell({ type: "title", title: (title = now) });
      window.setTimeout(() => {
        const undo = undoing();
        const history = { canUndo: Boolean(undo?.canUndo()), canRedo: Boolean(undo?.canRedo()) };
        if (JSON.stringify(history) === told) return;
        told = JSON.stringify(history);
        tell({ type: "history", ...history });
      }, 0);
    };
    doc.on("update", changed);
    window.addEventListener("pagehide", saver.flush);
    onBoard({
      undo: () => void undoing()?.undo(),
      redo: () => void undoing()?.redo(),
      send: saver.flush,
      library(next, face) {
        setLibrary(next);
        setIcon(face);
      },
    });
    return () => {
      doc.off("update", changed);
      for (const kind of touches) document.removeEventListener(kind, touch, true);
      window.removeEventListener("pagehide", saver.flush);
    };
  }, [doc, live, onBoard, opening.editable]);

  // A page that was made in this notebook gets its block here too. Private ones are only listed.
  useEffect(() => {
    if (!opening.notebook || !opening.editable || !live) return;
    const inside = library.filter((item) => item.notebookId === opening.id && !item.onlyYou);
    // One that this phone doesn't list may be someone else's, so only a page that moved is taken out.
    const left = (id: string) =>
      library.some(
        (item) => item.id === id && (item.notebookId !== opening.id || Boolean(item.onlyYou)),
      );
    reconcileNotebook(
      doc,
      inside.map((item) => item.id),
      left,
    );
  }, [doc, library, live, opening]);

  const host = useMemo<PageHost>(
    () => ({
      async upload(file, onProgress) {
        const saved = await keepFile(file);
        assets.current.set(saved.id, URL.createObjectURL(file));
        onProgress?.(1);
        return {
          url: SCHEME + saved.id,
          mime: file.type || "application/octet-stream",
          size: file.size,
          name: file.name,
        };
      },
      members: async (query) => {
        const wanted = query.trim().toLowerCase();
        return opening.people.filter(
          (person) => !wanted || person.name.toLowerCase().includes(wanted),
        );
      },
      resolveAsset(src) {
        if (!src.startsWith(SCHEME)) return null;
        const id = src.slice(SCHEME.length);
        const known = assets.current.get(id);
        if (known !== undefined) return known;
        assets.current.set(id, null);
        void readAsset(id).then((data) => {
          assets.current.set(id, data);
          refreshAssets();
        });
        return null;
      },
      linkClick: (url) => tell({ type: "link", url }),
      items: store.items,
      File: Shown,
      open: openItem,
      create: opening.editable
        ? async (kind) => {
            const id = await makeNew(kind);
            if (id && opening.notebook) markPlaced(doc, id);
            return id;
          }
        : undefined,
      emoji,
      math: noteMath,
    }),
    [doc, emoji, opening, store],
  );

  return (
    <FormFactorProvider value="touch">
      <LibraryContext value={library}>
        <PageEditor
          doc={doc}
          awareness={live?.room.awareness}
          user={opening.me}
          editable={opening.editable}
          file={{ id: opening.id, name: opening.name }}
          host={host}
          icon={icon}
          onIcon={
            opening.editable
              ? (next) => {
                  setIcon(next);
                  tell({ type: "icon", icon: next });
                }
              : undefined
          }
          mark={opening.notebook ? <LibraryItemIcon kind="notebook" /> : undefined}
          under={opening.notebook ? <OtherPages doc={doc} notebook={opening.id} /> : undefined}
          onReady={(ready) => {
            page.current = ready;
            if (ready) tell({ type: "opened" });
          }}
        />
      </LibraryContext>
      <NoticeViewport />
    </FormFactorProvider>
  );
}
