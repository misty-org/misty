import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type * as Y from "yjs";
import { refreshAssets, type PageHost } from "@misty/ui/page";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import { ItemIcon } from "@/features/spaces/library/LibraryMenus";
import { useLibrary } from "@/features/spaces/library/LibraryProvider";
import { makeLibraryItem } from "@/features/spaces/library/library_new";
import { isShared, titleOf, type Shelf } from "@/features/spaces/library/library_shelf";
import { ARTIFACT_SCHEME } from "@/features/spaces/rooms/use_artifact_images";
import { useTaskPeople } from "@/features/spaces/tasks/TaskFace";
import { personColor } from "@/shared/lib/person_tone";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { markPlaced } from "./notebook_blocks";
import { pageApi } from "./page_api";
import { usePageEmoji } from "./page_emoji";
import { pageItems } from "./page_items";
import { pageMath } from "./page_math";
import { makeAssetResolver, pageAssetVersion } from "./page_assets";
import { unfurlPageLink } from "./page_unfurl";
import { PageFile, uploadInto } from "./PageFile";

/** The Library as an open page sees it. */
function useItems(shelf: Shelf, loaded: boolean, self: string): PageHost["items"] {
  const [store] = useState(() => pageItems(self));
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

export function usePageHost(options: {
  artifact: Artifact;
  doc: Y.Doc;
  me: { id: string; name: string };
  editable: boolean;
}): PageHost {
  const { artifact, doc, me, editable } = options;
  const spaceId = artifact.space_id;
  const { shelf, loaded, canWrite, open } = useLibrary();
  const { members } = useTaskPeople(spaceId);
  const emoji = usePageEmoji();
  const items = useItems(shelf, loaded, artifact.id);
  const assets = useMemo(() => makeAssetResolver(spaceId), [spaceId]);
  useEffect(() => () => assets.dispose(), [assets]);
  useEffect(() => pageAssetVersion.subscribe(() => refreshAssets()), []);
  const latest = useRef(artifact);
  latest.current = artifact;
  const api = useMemo(
    () => pageApi({ spaceId, artifact: () => latest.current, doc, me, editable }),
    // `me` is made anew with every render; who it is does not change under an open page.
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
    unfurl: unfurlPageLink,
    linkClick: (url) => void openExternalLink(url),
    api,
    items,
    File: PageFile,
    open(id, block) {
      const item = shelf.find(id);
      if (item) open(item, block);
    },
    create: canWrite
      ? async (kind) => {
          const page = latest.current;
          const notebookId = page.notebook ? page.id : page.notebook_id;
          // Next to this page, and seen by the same people.
          const place = { notebookId: notebookId || undefined, shared: isShared(page) };
          const made = await makeLibraryItem(spaceId, kind, place);
          // The page puts the block where it was asked for; the notebook must not add another.
          if (page.notebook) markPlaced(doc, made.id);
          announceArtifact(made);
          return made.id;
        }
      : undefined,
    emoji,
    math: pageMath,
  };
}
