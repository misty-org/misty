import { Plug } from "lucide-react";
import { useEffect, useState } from "react";
import { directAppsAPI, openAgentsHub, openFolderFile, searchFolderFiles } from "@/features/agents";
import { FileNameIcon, sourcesAPI } from "@/features/files";
import {
  openFilesPage,
  revealInFiles,
  searchSpaceText,
  useSpacesStore,
  type SpaceSearchHit,
} from "@/features/spaces";
import { useSettingsStore } from "@/features/settings";
import { selectSearchSources } from "./search_sources";
import { excerpt, fieldScore, markParts, matchScore, type Part } from "./search_rank";
import type { OpenIn, SearchHit } from "./search_types";
import { icon, spaceGroups, spaceIcons } from "./SearchIcons";

const plain = (text: string): Part[] => (text ? [{ text, marked: false }] : []);

export function useRemoteHits({
  spaceId,
  words,
  asking,
  openRoute,
  openIn,
}: {
  spaceId: string;
  words: string;
  asking: boolean;
  openRoute(route: string): void;
  openIn(route: string, place: OpenIn): void;
}) {
  const [remote, setRemote] = useState<{ key: string; hits: SearchHit[]; waiting: number }>({
    key: "",
    hits: [],
    waiting: 0,
  });
  const searchSettings = useSettingsStore((state) => state.settings?.document.search);
  const include = selectSearchSources({ search: searchSettings });
  const spaces = useSpacesStore((state) => state.spaces);
  const others = spaces
    .filter((space) => space.id !== spaceId)
    .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
    .slice(0, 16);
  const spacesKey = others.map((space) => space.id).join(",");
  const remoteKey = `${spaceId}\n${spacesKey}\n${include.key}\n${asking ? "" : words}`;
  useEffect(() => {
    if (asking || words.length < 2) {
      setRemote({ key: remoteKey, hits: [], waiting: 0 });
      return;
    }
    const controller = new AbortController();
    const { signal } = controller;
    const sources: (() => Promise<SearchHit[]>)[] = [];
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
        open: () => openRoute(hit.href),
        openIn: (place) => openIn(hit.href, place),
      };
    };
    const current = spaces.find((space) => space.id === spaceId);
    if (current) {
      sources.push(async () =>
        (await searchSpaceText(spaceId, words, signal)).map((hit, index) =>
          spaceHit(hit, Math.max(fieldScore(words, hit.title, hit.text), 6 - index * 0.2), current),
        ),
      );
    }
    for (const space of others)
      sources.push(async () =>
        (await searchSpaceText(space.id, words, signal, { tasks: false, limit: 6 })).map(
          (hit, index) =>
            spaceHit(hit, Math.max(fieldScore(words, hit.title, hit.text), 5 - index * 0.2), space),
        ),
      );
    if (include.files)
      sources.push(async () =>
        (await sourcesAPI.search(words, {}, 12)).map((found) => {
          const item = found.item.kind === "disk" ? found.item.entry : found.item.stat;
          const path = item.path;
          const folder = path.slice(0, Math.max(0, path.lastIndexOf("/"))) || "/";
          const modified =
            found.item.kind === "disk" ? found.item.entry.modifiedMs : found.item.stat.modified;
          return {
            id: `content:${found.item.kind === "disk" ? "" : found.item.source}:${path}`,
            kind: "files" as const,
            group: "Files",
            title: item.name,
            detail: folder.split("/").pop() || folder,
            excerpt: found.snippet ? excerpt(found.snippet, words) : plain(folder),
            icon: <FileNameIcon name={item.name} />,
            match: Math.max(matchScore(item.name, words), 3),
            link: found.item.kind === "disk" ? path : undefined,
            preview: {
              file:
                found.item.kind === "disk"
                  ? { path, name: item.name, modifiedMs: modified }
                  : undefined,
              quote: found.snippet ? markParts(found.snippet, words) : undefined,
              facts: modified
                ? [{ label: "Changed", value: new Date(modified).toLocaleString() }]
                : [],
            },
            open: () => {
              if (found.item.kind === "disk") revealInFiles(path);
              else openFilesPage();
            },
          };
        }),
      );
    if (include.files)
      sources.push(async () =>
        (await searchFolderFiles((name, rel) => fieldScore(words, name, rel))).map((file) => ({
          id: `file:${file.path}`,
          kind: "files" as const,
          group: "Files",
          title: file.name,
          excerpt: plain(file.rel),
          icon: <FileNameIcon name={file.name} />,
          match: file.match,
          open: () => {
            openRoute(openFolderFile(file.path));
          },
        })),
      );
    if (include.apps)
      sources.push(async () => {
        const { apps } = await directAppsAPI.catalog(words, 0);
        return apps.slice(0, 6).flatMap((app) => {
          const match = fieldScore(words, app.name, app.description);
          if (!match) return [];
          return [
            {
              id: `app:${app.url}`,
              kind: "apps" as const,
              group: "Apps",
              title: `Connect ${app.name}`,
              detail: app.description ? undefined : "App",
              excerpt: app.description ? plain(app.description) : undefined,
              icon: icon(Plug),
              match,
              open: () => openAgentsHub("connections"),
            },
          ];
        });
      });
    setRemote((current) => ({
      key: remoteKey,
      hits: current.key === remoteKey ? current.hits : [],
      waiting: sources.length,
    }));
    const timer = window.setTimeout(() => {
      for (const source of sources)
        void source()
          .then((hits) => {
            if (signal.aborted) return;
            setRemote((current) =>
              current.key === remoteKey
                ? { ...current, hits: [...current.hits, ...hits], waiting: current.waiting - 1 }
                : current,
            );
          })
          .catch(() => {
            if (signal.aborted) return;
            setRemote((current) =>
              current.key === remoteKey ? { ...current, waiting: current.waiting - 1 } : current,
            );
          });
    }, 180);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [remoteKey, openRoute, openIn]);

  return { remote, remoteKey };
}
