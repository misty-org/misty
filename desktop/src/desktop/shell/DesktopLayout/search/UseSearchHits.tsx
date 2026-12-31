import { Bot, Galaxy, Hammer, Hash, Settings, User } from "lucide-react";
import { useMemo } from "react";
import { useAuth } from "@/features/account";
import { useCommands } from "@/features/commands";
import { openSettings, searchSettings } from "@/features/settings";
import {
  conversationPath,
  kindIcon,
  spaceChatPath,
  spaceNavigationName,
  spacesAPI,
  useSearchableArtifacts,
  useSpaceConversationList,
  useSpaceGallery,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";
import { useBotsStore } from "@/features/sessions";
import { FileNameIcon } from "@/features/file-access";
import { useBrowserTabs } from "@/features/browser";
import { isHubSection } from "@/shared/lib/hubRoute";
import { shellSwitchSpace } from "@/shell/shellNavigationPort";
import { itemToneClass } from "@misty-ui/desktop";
import { excerpt, fieldScore, matchScore } from "@/features/search";
import { useBuildThreadsState } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import { useBotChats } from "@/desktop/shell/DesktopLayout/bots/botChats";
import { useInboxState } from "@/desktop/shell/DesktopLayout/inbox/InboxButton";
import { useListStore } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { buildZeroQueryGroups } from "./zeroQueryGroups";
import { commandIcon } from "./commandIcon";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { usePinnedCommands, useSearchUses } from "./searchStore";
import { icon } from "./SearchIcons";
import { newThreadIn, switchSpace, tabHits, workHits } from "./searchHits";
import { rankHits } from "@misty/work/search/searchGroups";
import { useRemoteHits } from "./UseRemoteHits";
import { chatTextHitId, useChatTextHits } from "./useChatTextHits";
import type { QuickOpenSource } from "./quickOpen";
import type { SearchQuery } from "./searchQuery";
import type { SearchPlace } from "./searchPlaces";
import type { OpenIn, SearchHit, SearchKind } from "./searchTypes";

interface SearchContext {
  enabled?: boolean;
  query: SearchQuery;
  kind: SearchKind;
  here?: SearchKind;
  jump?: QuickOpenSource;
  openRoute(route: string): void;
  openIn(route: string, place: OpenIn): void;
  places: SearchPlace[];
  personalFiles?: readonly SearchHit[];
}

interface SearchResults {
  hits: SearchHit[];
  zeroGroups: [string, SearchHit[]][];
  waiting: boolean;
}

export function useSearchHits(context: SearchContext): SearchResults {
  const { enabled = true, query, kind, jump, openRoute, openIn, places } = context;
  const words = query.text;
  const { user } = useAuth();
  const space = useWindowSpace();
  const spaceId = enabled ? (space?.id ?? "") : "";
  const spaces = useSpacesStore((state) => state.spaces);
  const spaceMembers = useSpacesStore((state) => (spaceId ? state.membersBySpace?.[spaceId] : undefined));
  const spaceConversations = useSpaceConversationList(spaceId).data;
  const gallery = useSpaceGallery(spaceId, enabled ? (user?.id ?? "") : "");
  const commands = useCommands();
  const uses = useSearchUses((state) => state.uses);
  const pinnedCommandIds = usePinnedCommands((state) => state.ids);
  const found = useSearchableArtifacts(spaceId);
  const { account, profile, windowId } = useNavigationOwner();
  const buildScope = globalScopeKey(account, profile, windowId);
  const { threads: buildThreads } = useBuildThreadsState(buildScope);
  const repos = useRepositoryRegistry(buildScope);
  const botsById = useBotsStore((state) => state.botsById);
  const botWaiting = useBotChats((state) => state.waiting);
  const workflows = useListStore((state) => state.lists.overview?.workflows);
  const browserTabs = useBrowserTabs((state) => state.tabs);
  const inbox = useInboxState();

  const waitingThreadRoutes = useMemo(() => {
    const map = new Map<string, "waiting" | "working">();
    for (const item of inbox.live) {
      if (item.route) map.set(item.route, "waiting");
    }
    for (const item of inbox.working) {
      if (item.route && !map.has(item.route)) map.set(item.route, "working");
    }
    return map;
  }, [inbox.live, inbox.working]);

  const botWaitingIds = useMemo(() => new Set(botWaiting.map((item) => item.bot_id)), [botWaiting]);

  const switchSpaceHit = useMemo(
    () => switchSpace({ words, spaces, space: space ?? undefined }),
    [spaces, space, words],
  );
  const newThreadInHit = useMemo(
    () => newThreadIn({ words, repos, buildScope, openRoute }),
    [repos, buildScope, openRoute, words],
  );

  // Live "Needs you" Inbox hits
  const needsYouHits = useMemo<SearchHit[]>(() => {
    if (!enabled) return [];
    const out: SearchHit[] = [];
    for (const item of inbox.live) {
      if (!item.route) continue;
      const route = item.route;
      const score = words ? fieldScore(words, item.title, item.detail ?? "") : 20;
      if (words && !score) continue;
      out.push({
        id: `inbox:${item.id}`,
        kind: "workspaces",
        also: ["all"],
        group: "Needs you",
        title: item.title,
        detail: item.detail,
        dot: "waiting",
        icon: icon(item.botState ? Bot : Hammer),
        match: score,
        preview: {
          facts: [
            { label: "Status", value: "Waiting on you" },
            ...(item.detail ? [{ label: "Where", value: item.detail }] : []),
          ],
        },
        open: () => openRoute(route),
        openIn: (place) => openIn(route, place),
      });
    }
    return out;
  }, [enabled, inbox.live, words, openRoute, openIn]);

  const local = useMemo(() => {
    if (!enabled) return [];
    const hits: SearchHit[] = [...needsYouHits];
    const typed = words.length > 0;

    if (switchSpaceHit && (!typed || switchSpaceHit.match > 0)) {
      hits.push(switchSpaceHit);
    }
    if (newThreadInHit && (!typed || newThreadInHit.match > 0)) {
      hits.push(newThreadInHit);
    }

    // Go to places
    for (const place of places) {
      const match = typed
        ? fieldScore(words, place.label, place.detail ?? "", ...(place.keywords ?? []))
        : 1;
      if (!match) continue;
      hits.push({
        id: `place:${place.id}`,
        kind: "commands",
        group: "Go to",
        title: place.label,
        detail: place.detail,
        icon: icon(place.icon),
        match,
        shortcutId: place.shortcutId,
        open: place.open,
      });
    }

    // Commands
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
        icon: icon(commandIcon(command, isPinned)),
        match: isPinned ? match + 1000 : match,
        shortcutId: command.shortcutId,
        open: () => command.run(),
      });
    }

    hits.push(
      ...workHits({
        words,
        kind,
        buildScope,
        buildThreads,
        repos,
        botsById,
        botWaitingIds,
        workflows,
        waitingThreadRoutes,
        openRoute,
        openIn,
      }),
    );

    // Spaces (direct match when typed or in Space scope)
    if (typed || kind === "space") {
      for (const candidate of spaces) {
        const name = spaceNavigationName(candidate);
        const match = typed ? fieldScore(words, name, "space") : 0;
        if (!match) continue;
        hits.push({
          id: `switch-space:${candidate.id}`,
          kind: "space",
          group: "Spaces",
          title: name,
          detail: candidate.id === spaceId ? "Current Space" : "Switch Space",
          icon: icon(Galaxy),
          match,
          open: () => {
            if (candidate.id !== spaceId) shellSwitchSpace(candidate.id);
          },
        });
      }
    }

    hits.push(...tabHits({ words, kind, jump, browserTabs, openRoute, openIn }));

    // Space channels (every readable channel, even without recent messages)
    if (spaceId && (typed || kind === "space")) {
      const seenHrefs = new Set(gallery.items.map((item) => item.href));
      for (const conv of spaceConversations ?? []) {
        if (conv.readable === false || conv.archived_at) continue;
        const href = conversationPath(spaceId, conv);
        if (seenHrefs.has(href)) continue;
        const isDirect = conv.audience === "direct" || conv.audience === "group";
        const label = isDirect
          ? conv.title ||
            conv.participants
              .filter((p) => p.user_id !== user?.id)
              .map((p) => p.name)
              .join(", ") ||
            "Direct chat"
          : `#${conv.title}`;
        const match = typed ? fieldScore(words, label, conv.topic ?? "") : 0.4;
        if (typed && !match) continue;
        hits.push({
          id: `channel:${conv.id}`,
          kind: "space",
          group: isDirect ? "Direct messages" : "Channels",
          title: label,
          detail: conv.topic || (conv.kind === "voice" ? "Voice" : conv.kind === "forum" ? "Forum" : "Channel"),
          icon: icon(Hash),
          match,
          also: ["space"],
          open: () => openRoute(href),
          openIn: (place) => openIn(href, place),
        });
      }
      // Space people: jump straight into a Space DM with them
      for (const member of spaceMembers ?? []) {
        if (member.user_id === user?.id) continue;
        const name = member.name || member.username || "Member";
        const match = typed ? fieldScore(words, name, member.email ?? "") : 0;
        if (!match) continue;
        hits.push({
          id: `person:${spaceId}:${member.user_id}`,
          kind: "space",
          group: "People",
          title: name,
          detail: space?.name ? `Message in ${space.name}` : "Direct message",
          icon: icon(User),
          match,
          also: ["space"],
          open: () => {
            void spacesAPI
              .createConversation(spaceId, "", { audience: "direct", userId: member.user_id })
              .then((conv) => openRoute(conversationPath(spaceId, conv)))
              .catch(() => openRoute(spaceChatPath(spaceId)));
          },
        });
      }
    }

    // Space gallery items (channels, tasks, recent Space activity)
    for (const item of gallery.items) {
      const match = typed ? fieldScore(words, item.title, item.excerpt) : 0.5;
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

    // Space Library Artifacts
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

    // Settings & Hub
    if (typed)
      for (const setting of searchSettings(words)) {
        hits.push({
          id: `setting:${setting.key}`,
          kind: "settings",
          also: ["commands"],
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
    places,
    openIn,
    commands,
    pinnedCommandIds,
    buildThreads,
    buildScope,
    repos,
    botsById,
    botWaitingIds,
    workflows,
    spaces,
    space,
    spaceId,
    spaceMembers,
    spaceConversations,
    user?.id,
    jump,
    browserTabs,
    gallery.items,
    found.artifacts,
    openRoute,
    enabled,
    needsYouHits,
    switchSpaceHit,
    newThreadInHit,
    waitingThreadRoutes,
  ]);

  const remote = useRemoteHits({
    spaceId,
    filesOnly: kind === "files",
    words: kind === "workspaces" || kind === "tabs" || kind === "commands" ? "" : words,
    openRoute,
    openIn,
  });

  const chatText = useChatTextHits({
    account: account || (user?.id ?? ""),
    buildScope,
    words: enabled && (kind === "all" || kind === "workspaces") ? words : "",
    openRoute,
  });

  const hits = useMemo(() => {
    const now = Date.now();
    // A thread already found by its name isn't listed again for its text.
    const named = new Set(
      local
        .filter((hit) => hit.id.startsWith("build-thread:"))
        .map((hit) => chatTextHitId(hit.id.slice("build-thread:".length))),
    );
    const said = chatText.hits.filter((hit) => !named.has(hit.id));
    const all = [...(context.personalFiles ?? []), ...local, ...remote.hits, ...said];
    return rankHits(all, kind, words, uses, context.here, now).ranked;
  }, [local, remote.hits, chatText.hits, kind, uses, words, context.here, context.personalFiles]);

  const zeroGroups = useMemo<[string, SearchHit[]][]>(
    () =>
      buildZeroQueryGroups({
        enabled,
        words,
        kind,
        needsYouHits,
        local,
        hits,
        newThreadInHit,
        switchSpaceHit,
      }),
    [enabled, words, kind, needsYouHits, local, hits, newThreadInHit, switchSpaceHit],
  );

  return {
    hits,
    zeroGroups,
    waiting:
      chatText.waiting ||
      (kind !== "workspaces" &&
        kind !== "tabs" &&
        kind !== "commands" &&
        (remote.waiting || gallery.loading || (words.length > 0 && found.loading))),
  };
}
