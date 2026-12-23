import { useSearchSources, type SearchSource } from "@misty/work/search/search_sources";
import { useLayoutEffect, useRef } from "react";
import { openFolderFile, searchFolderFiles } from "@/features/agents";
import { FileNameIcon } from "@/features/files";
import { searchSpaceText, useSpacesStore, type SpaceSearchHit } from "@/features/spaces";
import { excerpt, fieldScore, markParts, type Part } from "@/features/search";
import type { OpenIn, SearchHit } from "./search_types";
import { icon, spaceGroups, spaceIcons } from "./SearchIcons";

const plain = (text: string): Part[] => (text ? [{ text, marked: false }] : []);

export function useRemoteHits({
  spaceId,
  words,
  filesOnly,
  openRoute,
  openIn,
}: {
  spaceId: string;
  words: string;
  filesOnly?: boolean;
  openRoute(route: string): void;
  openIn(route: string, place: OpenIn): void;
}) {
  const spaces = useSpacesStore((state) => state.spaces);
  const others = spaces
    .filter((space) => !space.is_personal && space.id !== spaceId)
    .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
    .slice(0, 16);
  const spacesKey = others.map((space) => space.id).join(",");
  const go = useRef({ openRoute, openIn });
  useLayoutEffect(() => {
    go.current = { openRoute, openIn };
  }, [openRoute, openIn]);
  const key =
    words.length < 2 ? "" : `${spaceId}\n${spacesKey}\n${filesOnly ? "files" : "all"}\n${words}`;
  return useSearchSources<SearchHit>(key, () => {
    const sources: SearchSource<SearchHit>[] = [];
    const spaceHit = (
      hit: SpaceSearchHit,
      match: number,
      where: { id: string; name: string },
    ): SearchHit => {
      const here = where.id === spaceId;
      const message = hit.kind === "message";
      const when = hit.updatedAt ? new Date(hit.updatedAt).toLocaleString() : "";
      return {
        id: `${hit.kind}:${hit.id}`,
        kind: message ? "messages" : "space",
        also: here ? ["space"] : undefined,
        group: spaceGroups[hit.kind],
        title: message && !here ? `${hit.title} in ${where.name}` : hit.title,
        detail: message ? undefined : "Task",
        excerpt: hit.text ? excerpt(hit.text, words) : undefined,
        icon: icon(spaceIcons[hit.kind]),
        updatedAt: hit.updatedAt,
        match,
        preview: {
          message: message ? { spaceId: where.id, id: hit.id } : undefined,
          task: message ? undefined : { spaceId: where.id, id: hit.id },
          quote: hit.text ? markParts(hit.text, words) : undefined,
          facts: when
            ? [{ label: message ? "Sent" : "Space", value: message ? when : where.name }]
            : [],
        },
        open: () => go.current.openRoute(hit.href),
        openIn: (place) => go.current.openIn(hit.href, place),
      };
    };
    const current = spaces.find((space) => space.id === spaceId);
    if (current && !filesOnly) {
      sources.push(async (signal) =>
        (await searchSpaceText(spaceId, words, signal))
          .filter((hit) => !current.is_personal || hit.kind !== "message")
          .map((hit, index) =>
            spaceHit(
              hit,
              Math.max(fieldScore(words, hit.title, hit.text), 6 - index * 0.2),
              current,
            ),
          ),
      );
    }
    for (const space of filesOnly ? [] : others)
      sources.push(async (signal) =>
        (await searchSpaceText(space.id, words, signal, { tasks: false, limit: 6 })).map(
          (hit, index) =>
            spaceHit(hit, Math.max(fieldScore(words, hit.title, hit.text), 5 - index * 0.2), space),
        ),
      );
    sources.push(async () =>
      (
        await searchFolderFiles((name, rel) => fieldScore(words, name, rel), filesOnly ? 40 : 8)
      ).map((file) => ({
        id: `file:${file.path}`,
        kind: "files" as const,
        group: "Files",
        title: file.name,
        excerpt: plain(file.rel),
        icon: <FileNameIcon name={file.name} />,
        match: file.match,
        open: () => {
          go.current.openRoute(openFolderFile(file.path));
        },
      })),
    );
    return sources;
  });
}
