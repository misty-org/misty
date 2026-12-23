import { MessagesSquare, Galaxy, Settings, TerminalSquare, type LucideIcon } from "lucide-react";
import { useMemo } from "react";
import { useAuth } from "@/features/account";
import { useCommands } from "@/features/commands";
import { openSettings, searchSettings } from "@/features/settings";
import {
  kindIcon,
  useSearchableArtifacts,
  useSpaceGallery,
  useWindowSpace,
  useSpacesStore,
} from "@/features/spaces";
import { FileNameIcon } from "@/features/files";
import { itemToneClass } from "@misty/ui";
import { excerpt, fieldScore, matchScore } from "@/features/search";
import { useSearchUses } from "./search_store";
import { icon } from "./SearchIcons";
import { rankHits } from "@/features/search/search_groups";
import { useRemoteHits } from "./UseRemoteHits";
import type { SearchQuery } from "./search_query";
import type { SearchPlace } from "./search_places";
import type { OpenIn, SearchHit, SearchKind } from "./search_types";

const pages: { label: string; icon: LucideIcon; route(base: string): string; space?: boolean }[] = [
  { label: "Space", icon: Galaxy, route: (base) => base, space: true },
  { label: "Space chat", icon: MessagesSquare, route: (base) => `${base}/chat`, space: true },
];

interface SearchContext {
  enabled?: boolean;
  query: SearchQuery;
  kind: SearchKind;
  here?: SearchKind;
  openRoute(route: string): void;
  openIn(route: string, place: OpenIn): void;
  places: SearchPlace[];
  quickHits?: readonly SearchHit[];
  personalFiles?: readonly SearchHit[];
}

interface SearchResults {
  hits: SearchHit[];
  waiting: boolean;
}

export function useSearchHits(context: SearchContext): SearchResults {
  const { enabled = true, query, kind, openRoute, openIn, places } = context;
  const words = query.text;
  const { user } = useAuth();
  const space = useWindowSpace();
  const personalId = useSpacesStore((state) => state.spaces.find((item) => item.is_personal)?.id);
  const spaceId = enabled ? (space?.id ?? "") : "";
  const base = spaceId ? `/spaces/${encodeURIComponent(spaceId)}` : "";
  const gallery = useSpaceGallery(spaceId, enabled ? (user?.id ?? "") : "");
  const commands = useCommands();
  const uses = useSearchUses((state) => state.uses);
  const found = useSearchableArtifacts(spaceId);

  const local = useMemo(() => {
    if (!enabled) return [];
    const hits: SearchHit[] = [];
    const typed = words.length > 0;

    if (typed) {
      for (const place of places) {
        const match = fieldScore(words, place.label, ...(place.keywords ?? []));
        if (!match) continue;
        hits.push({
          id: `place:${place.id}`,
          kind: "commands",
          group: "Open",
          title: place.label,
          icon: icon(place.icon),
          match,
          shortcutId: place.shortcutId,
          open: place.open,
        });
      }
    }

    for (const page of pages) {
      if (page.space && (!base || spaceId === personalId)) continue;
      const match = typed ? matchScore(page.label, words) : 0;
      if (!match) continue;
      hits.push({
        id: `page:${page.label}`,
        kind: "commands",
        group: "Go to",
        title: page.label,
        icon: icon(page.icon),
        match,
        open: () => openRoute(page.route(base)),
        openIn: (place) => openIn(page.route(base), place),
      });
    }

    for (const command of commands) {
      if (command.available && !command.available()) continue;
      const title = command.title();
      const match = typed
        ? fieldScore(words, title, ...(command.keywords?.() ?? []))
        : kind === "commands"
          ? 1
          : 0;
      if (!match) continue;
      hits.push({
        id: `command:${command.id}`,
        kind: "commands",
        group: "Commands",
        title,
        icon: icon(TerminalSquare),
        match,
        shortcutId: command.shortcutId,
        open: () => command.run(),
      });
    }

    for (const item of gallery.items) {
      const match = typed ? fieldScore(words, item.title, item.excerpt) : 0;
      if (typed && !match) continue;
      const { Icon, tone, label } = kindIcon[item.kind];
      hits.push({
        id: `space:${item.href}`,
        kind: "space",
        group: "Space",
        title: item.title,
        detail: label,
        excerpt:
          typed && item.excerpt && !matchScore(item.title, words)
            ? excerpt(item.excerpt, words)
            : undefined,
        icon: <Icon className={itemToneClass(tone)} aria-hidden />,
        updatedAt: item.updatedAt,
        match,
        also: ["space"],
        preview: {
          quote: item.excerpt
            ? typed
              ? excerpt(item.excerpt, words, 400)
              : [{ text: item.excerpt, marked: false }]
            : undefined,
          facts: item.updatedAt
            ? [{ label: "Changed", value: new Date(item.updatedAt).toLocaleString() }]
            : [],
        },
        open: () => openRoute(item.href),
        openIn: (place) => openIn(item.href, place),
      });
    }

    if (typed)
      for (const item of found.artifacts) {
        const { artifact } = item;
        const match = fieldScore(words, artifact.name, artifact.path, item.kind, item.project);
        if (!match) continue;
        const pathMatch = artifact.path && !matchScore(artifact.name, words);
        hits.push({
          id: `artifact:${artifact.id}`,
          kind: "space",
          also: ["files"],
          group: "Artifacts",
          title: artifact.name,
          detail: item.kind,
          excerpt: pathMatch ? excerpt(artifact.path, words) : undefined,
          icon: <FileNameIcon name={artifact.name} />,
          updatedAt: artifact.updated_at,
          match,
          preview: {
            artifact,
            facts: [
              { label: "Kind", value: item.kind },
              { label: "Project", value: item.project },
              { label: "Path", value: artifact.path },
              { label: "Size", value: item.size },
              { label: "Versions", value: String(artifact.version_count) },
              { label: "Opens in", value: item.app },
              {
                label: "Changed",
                value: artifact.updated_at ? new Date(artifact.updated_at).toLocaleString() : "",
              },
            ],
          },
          open: () => openRoute(item.route),
          openIn: (place) => openIn(item.route, place),
        });
      }

    if (typed)
      for (const setting of searchSettings(words)) {
        hits.push({
          id: `setting:${setting.key}`,
          kind: "settings",
          group: "Settings",
          title: setting.label,
          detail: "Settings",
          icon: icon(Settings),
          match: matchScore(setting.label, words) || 2,
          open: () => openSettings(setting.page, setting.focus || undefined),
        });
      }
    return hits;
  }, [
    words,
    kind,
    base,
    places,
    openIn,
    commands,
    personalId,
    spaceId,
    gallery.items,
    found.artifacts,
    openRoute,
    enabled,
  ]);

  const { remote, remoteKey } = useRemoteHits({
    spaceId,
    filesOnly: kind === "files",
    words,
    openRoute,
    openIn,
  });

  const hits = useMemo(() => {
    const now = Date.now();
    const found = [
      ...(context.quickHits ?? []),
      ...(context.personalFiles ?? []),
      ...local,
      ...(remote.key === remoteKey ? remote.hits : []),
    ];
    return rankHits(found, kind, words, uses, context.here, now).ranked;
  }, [
    local,
    remote,
    remoteKey,
    kind,
    uses,
    words,
    context.here,
    context.quickHits,
    context.personalFiles,
  ]);

  return {
    hits,
    waiting:
      (remote.key !== remoteKey && words.length >= 2) ||
      remote.waiting > 0 ||
      gallery.loading ||
      (words.length > 0 && found.loading),
  };
}
