import { useEffect, useRef } from "react";
import type * as Y from "yjs";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { fileNameFor, onRenamed } from "@/features/spaces/library/library_names";
import { untitled } from "@/features/spaces/library/library_new";
import { titleOf } from "@/features/spaces/library/library_shelf";
import { pageMeta } from "./page_codec";

const RENAME_AFTER_MS = 800;
const SETTLE_AFTER_MS = 5_000;

const titleIn = (doc: Y.Doc) => String(pageMeta(doc).get("title") ?? "");
const emptyName = (artifact: Artifact) => untitled[artifact.notebook ? "notebook" : "page"];
const nameWith = (artifact: Artifact, title: string) =>
  fileNameFor(artifact.name, title.trim() || emptyName(artifact));
/** A file still called "Untitled page" is a page without a title. */
const titleFrom = (artifact: Artifact) => {
  const title = titleOf(artifact);
  return title === emptyName(artifact) ? "" : title;
};

/** Keeps a page's title and its file's name the same: typing the title renames the file, and
 *  renaming the file in the Library changes the title. */
export function usePageTitle(
  doc: Y.Doc,
  artifact: Artifact,
  editable: boolean,
  rename: (name: string) => Promise<void>,
) {
  const latest = useRef({ artifact, rename });
  latest.current = { artifact, rename };

  useEffect(() => {
    if (!editable) return;
    const meta = pageMeta(doc);
    let timer = 0;
    let typed = false;
    const setTitle = (title: string) => {
      if (title !== titleIn(doc)) doc.transact(() => meta.set("title", title), "rename");
    };
    const save = () => {
      window.clearTimeout(timer);
      if (!typed) return;
      typed = false;
      const { artifact: now, rename: give } = latest.current;
      const name = nameWith(now, titleIn(doc));
      if (name !== now.name) void give(name).catch(() => undefined);
    };
    const changed = (event: Y.YMapEvent<unknown>, transaction: Y.Transaction) => {
      // Only whoever typed it renames the file.
      if (!event.keysChanged.has("title") || !transaction.local) return;
      if (transaction.origin === "rename" || transaction.origin === "init-load") return;
      typed = true;
      window.clearTimeout(timer);
      timer = window.setTimeout(save, RENAME_AFTER_MS);
    };
    meta.observe(changed);
    const stop = onRenamed((item) => {
      if (item.id !== latest.current.artifact.id) return;
      typed = false;
      setTitle(titleFrom(item));
    });
    if (!titleIn(doc).trim()) setTitle(titleFrom(latest.current.artifact));
    return () => {
      stop();
      meta.unobserve(changed);
      save();
    };
  }, [doc, editable]);

  // Renamed while nobody had it open: the name people see in the Library wins.
  const { id, name, space_id: spaceId } = artifact;
  useEffect(() => {
    if (!editable) return;
    const timer = window.setTimeout(() => {
      const before = titleIn(doc);
      if (nameWith(latest.current.artifact, before) === latest.current.artifact.name) return;
      void artifactsAPI.get(spaceId, id).then(
        (fresh) => {
          if (titleIn(doc) !== before || nameWith(fresh, before) === fresh.name) return;
          doc.transact(() => pageMeta(doc).set("title", titleFrom(fresh)), "rename");
        },
        () => undefined,
      );
    }, SETTLE_AFTER_MS);
    return () => window.clearTimeout(timer);
  }, [doc, editable, id, name, spaceId]);
}
