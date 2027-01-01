import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type * as Y from "yjs";
import { refreshAssets, type NoteHost } from "@features/spaces/note/noteEditor";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import { announceArtifact } from "@features/spaces/artifacts/artifactEvents";
import { ItemIcon } from "@features/spaces/library/LibraryMenus";
import { useLibrary } from "@features/spaces/library/LibraryProvider";
import { makeLibraryItem } from "@features/spaces/library/libraryNew";
import { isShared, titleOf, type Shelf } from "@features/spaces/library/libraryShelf";
import { ARTIFACT_SCHEME } from "@features/spaces/rooms/useArtifactImages";
import { useTaskPeople } from "@features/spaces/tasks/TaskFace";
import { personColor } from "@shared/lib/personTone";
import { openExternalLink } from "@shared/platform/openExternalLink";
import { markPlaced } from "./notebookBlocks";
import { noteApi } from "./noteApiImport";
import { useNoteEmoji } from "./noteEmoji";
import { noteItems } from "./noteItems";
import { noteMath } from "./noteMath";
import { makeAssetResolver, noteAssetVersion } from "./noteAssets";
import { unfurlNoteLink } from "./noteUnfurl";
import { NoteFile, uploadInto } from "./NoteFile";

/** The Library as an open note sees it. */
function useItems(shelf: Shelf, loaded: boolean, self: string): NoteHost["items"] {
  const [store] = useState(() => noteItems(self));
  useLayoutEffect(() => {
    store.set(
      shelf.items.map((item) => {
        const book = shelf.bookOf(item);
        return {
          id: item.id,
          title: titleOf(item),
          icon: <ItemIcon item={item} />,
          detail: book ? titleOf(book) : undefined,
        };
      }),
      loaded,
    );
  }, [store, shelf, loaded]);
  return store.items;
}

export function useNoteHost(options: {
  artifact: Artifact;
  doc: Y.Doc;
  me: { id: string; name: string };
  editable: boolean;
}): NoteHost {
  const { artifact, doc, me, editable } = options;
  const spaceId = artifact.space_id;
  const { shelf, loaded, canWrite, open } = useLibrary();
  const { members } = useTaskPeople(spaceId);
  const emoji = useNoteEmoji();
  const items = useItems(shelf, loaded, artifact.id);
  const assets = useMemo(() => makeAssetResolver(spaceId), [spaceId]);
  useEffect(() => () => assets.dispose(), [assets]);
  useEffect(() => noteAssetVersion.subscribe(() => refreshAssets()), []);
  const latest = useRef(artifact);
  latest.current = artifact;
  const api = useMemo(
    () => noteApi({ spaceId, artifact: () => latest.current, doc, me, editable }),
    // `me` is made anew with every render; who it is does not change under an open note.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [spaceId, doc, me.id, me.name, editable],
  );
  return {
    async upload(file, onProgress) {
      const saved = await uploadInto(latest.current, file);
      onProgress?.(1);
      return {
        url: `${ARTIFACT_SCHEME}${saved.id}`,
        mime: file.type || "application/octet-stream",
        size: file.size,
        name: file.name,
      };
    },
    members: async (query) => {
      const words = query.trim().toLowerCase();
      return members
        .filter((member) => !words || member.name.toLowerCase().includes(words))
        .map((member) => ({
          id: member.user_id,
          name: member.name,
          color: personColor(member.user_id),
        }));
    },
    resolveAsset: assets.resolve,
    unfurl: unfurlNoteLink,
    linkClick: (url) => void openExternalLink(url),
    api,
    items,
    File: NoteFile,
    open(id, block) {
      const item = shelf.find(id);
      if (item) open(item, block);
    },
    create: canWrite
      ? async (kind) => {
          const note = latest.current;
          const notebookId = note.notebook ? note.id : note.notebook_id;
          // Next to this note, and seen by the same people.
          const place = { notebookId: notebookId || undefined, shared: isShared(note) };
          const made = await makeLibraryItem(spaceId, kind, place);
          // The note puts the block where it was asked for; the notebook must not add another.
          if (note.notebook) markPlaced(doc, made.id);
          announceArtifact(made);
          return made.id;
        }
      : undefined,
    emoji,
    math: noteMath,
  };
}
