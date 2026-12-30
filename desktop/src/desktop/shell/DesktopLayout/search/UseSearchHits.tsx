import {
  MessageSquare,
  MessagesSquare,
  Galaxy,
  Pin,
  Settings,
  TerminalSquare,
  type LucideIcon,
} from "lucide-react";
import { useMemo } from "react";
import { useAuth } from "@/features/account";
import { useCommands } from "@/features/commands";
import { openSettings, searchSettings } from "@/features/settings";
import {
  kindIcon,
  useSearchableArtifacts,
  useSpaceGallery,
  useWindowSpace,
} from "@/features/spaces";
import { FileNameIcon } from "@/features/file-access";
import { isHubSection } from "@/shared/lib/hub_route";
import { itemToneClass } from "@misty/ui";
import { excerpt, fieldScore, matchScore } from "@/features/search";
import {
  buildThreadPath,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { usePinnedCommands, useSearchUses } from "./search_store";
import { icon } from "./SearchIcons";
import { rankHits } from "@misty/work/search/search_groups";
import { useRemoteHits } from "./UseRemoteHits";
import type { SearchQuery } from "./search_query";
import type { SearchPlace } from "./search_places";
import type { OpenIn, SearchHit, SearchKind } from "./search_types";

const pages: { label: string; icon: LucideIcon; route(base: string): string; space?: boolean }[] = [
  { label: "Space", icon: Galaxy, route: (base) => base, space: true },
  { label: "Social", icon: MessagesSquare, route: (base) => `${base}/chat`, space: true },
];

interface SearchContext {
  enabled?: boolean;
  query: SearchQuery;
  kind: SearchKind;
  here?: SearchKind;
  openRoute(route: string): void;
  openIn(route: string, place: OpenIn): void;
  places: SearchPlace[];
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
  const spaceId = enabled ? (space?.id ?? "") : "";
  const base = spaceId ? `/spaces/${encodeURIComponent(spaceId)}` : "";
  const gallery = useSpaceGallery(spaceId, enabled ? (user?.id ?? "") : "");
  const commands = useCommands();
  const uses = useSearchUses((state) => state.uses);
  const pinnedCommandIds = usePinnedCommands((state) => state.ids);
  const found = useSearchableArtifacts(spaceId);
  const { account, profile, windowId } = useNavigationOwner();
  const buildScope = globalScopeKey(account, profile, windowId);
  const buildThreads = useBuildThreads(buildScope);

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
      if (page.space && !base) continue;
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
      const commandHitId = `command:${command.id}`;
      const isPinned =
        pinnedCommandIds.includes(commandHitId) || pinnedCommandIds.includes(command.id);
      const match = typed
        ? fieldScore(words, title, ...(command.keywords?.() ?? []))
        : kind === "commands" || isPinned
          ? isPinned
            ? 2000
            : 1
          : 0;
      if (!match) continue;
      hits.push({
        id: commandHitId,
        kind: "commands",
        group: isPinned ? "Pinned commands" : "Commands",
        title,
        icon: icon(isPinned ? Pin : TerminalSquare),
        match: isPinned ? match + 1000 : match,
        shortcutId: command.shortcutId,
        open: () => command.run(),
      });
    }

    for (const thread of buildThreads) {
      if (thread.archived) continue;
      const folderLabel =
        thread.folderName || thread.folderPath.split(/[\\/]/).filter(Boolean).pop() || "";
      const labelWords = (thread.labels ?? []).map((l) => l.name);
      const match = typed
        ? fieldScore(words, thread.title, folderLabel, thread.worktreeBranch ?? "", ...labelWords)
        : thread.pinned
          ? 2
          : kind === "workspaces"
            ? 1
            : 0;
      if (!match) continue;
      const route = buildThreadPath(thread.id);
      hits.push({
        id: `build-thread:${thread.id}`,
        kind: "workspaces",
        also: ["all" as SearchKind],
        group: "Build threads",
        title: thread.title,
        detail: [folderLabel, thread.worktreeBranch].filter(Boolean).join(", "),
        icon: icon(MessageSquare),
        updatedAt: thread.updatedAt ? new Date(thread.updatedAt).toISOString() : undefined,
        match: thread.pinned ? match + 100 : match,
        open: () => openRoute(route),
        openIn: (place) => openIn(route, place),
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
          detail: isHubSection(setting.page) ? "Hub" : "Settings",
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
    pinnedCommandIds,
    buildThreads,
    gallery.items,
    found.artifacts,
    openRoute,
    enabled,
  ]);

  const remote = useRemoteHits({
    spaceId,
    filesOnly: kind === "files",
    // Threads are only here, so looking for one sends nothing.
    words: kind === "workspaces" ? "" : words,
    openRoute,
    openIn,
  });

  const hits = useMemo(() => {
    const now = Date.now();
    const found = [...(context.personalFiles ?? []), ...local, ...remote.hits];
    return rankHits(found, kind, words, uses, context.here, now).ranked;
  }, [local, remote.hits, kind, uses, words, context.here, context.personalFiles]);

  return {
    hits,
    waiting:
      kind !== "workspaces" &&
      (remote.waiting || gallery.loading || (words.length > 0 && found.loading)),
  };
}
