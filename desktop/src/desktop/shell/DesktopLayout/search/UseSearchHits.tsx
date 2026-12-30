import {
  Archive,
  Bot,
  CalendarClock,
  Columns2,
  Copy,
  Folder,
  Galaxy,
  Globe,
  Hammer,
  Keyboard,
  Layers,
  ListTodo,
  MessageSquare,
  PanelLeft,
  Pin,
  PinOff,
  Plus,
  RefreshCw,
  Settings,
  Terminal,
  TerminalSquare,
  type LucideIcon,
} from "lucide-react";
import { useMemo } from "react";
import { useAuth } from "@/features/account";
import { useCommands } from "@/features/commands";
import { openSettings, searchSettings } from "@/features/settings";
import {
  kindIcon,
  spaceNavigationName,
  useSearchableArtifacts,
  useSpaceGallery,
  useSpacesStore,
  useWindowSpace,
} from "@/features/spaces";
import { useBotsStore } from "@/features/sessions";
import { FileNameIcon } from "@/features/file-access";
import { showTab, useBrowserTabs } from "@/features/browser";
import { isHubSection } from "@/shared/lib/hub_route";
import { browserAvailable } from "@/shared/platform/os";
import { shellSwitchSpace } from "@/shell/shell_navigation_port";
import { itemToneClass } from "@misty/ui";
import { excerpt, fieldScore, matchScore } from "@/features/search";
import {
  archiveBuildThread,
  buildThreadPath,
  createBuildThread,
  defaultBuildEngine,
  updateBuildThread,
  useBuildThreads,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { botsPath, useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import { useInboxState } from "@/desktop/shell/DesktopLayout/inbox/InboxButton";
import { useListStore } from "@/desktop/shell/DesktopLayout/workflows/workflow_lists";
import { workflowsPath } from "@/desktop/shell/DesktopLayout/workflows/workflow_paths";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { usePinnedCommands, useSearchUses } from "./search_store";
import { icon } from "./SearchIcons";
import { rankHits } from "@misty/work/search/search_groups";
import { useRemoteHits } from "./UseRemoteHits";
import type { QuickOpenSource } from "./quick_open";
import type { SearchQuery } from "./search_query";
import type { SearchPlace } from "./search_places";
import type { OpenIn, SearchHit, SearchKind } from "./search_types";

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

function commandIcon(command: { id: string }, isPinned: boolean): LucideIcon {
  if (isPinned) return Pin;
  const id = command.id.toLowerCase();
  if (id.includes("split") || id.includes("pane")) return Columns2;
  if (id.includes("sidebar")) return PanelLeft;
  if (id.includes("terminal") || id.includes("shell")) return Terminal;
  if (id.includes("settings")) return Settings;
  if (id.includes("space")) return Galaxy;
  if (id.includes("task")) return ListTodo;
  if (id.includes("file") || id.includes("explorer") || id.includes("folder")) return Folder;
  if (id.includes("browser")) return Globe;
  if (id.includes("refresh") || id.includes("reload")) return RefreshCw;
  if (id.includes("new_tab") || id.includes("new")) return Plus;
  if (id.includes("shortcut") || id.includes("key")) return Keyboard;
  if (id.includes("chat") || id.includes("thread")) return MessageSquare;
  return TerminalSquare;
}

function hostOfUrl(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}

export function useSearchHits(context: SearchContext): SearchResults {
  const { enabled = true, query, kind, jump, openRoute, openIn, places } = context;
  const words = query.text;
  const { user } = useAuth();
  const space = useWindowSpace();
  const spaceId = enabled ? (space?.id ?? "") : "";
  const spaces = useSpacesStore((state) => state.spaces);
  const gallery = useSpaceGallery(spaceId, enabled ? (user?.id ?? "") : "");
  const commands = useCommands();
  const uses = useSearchUses((state) => state.uses);
  const pinnedCommandIds = usePinnedCommands((state) => state.ids);
  const found = useSearchableArtifacts(spaceId);
  const { account, profile, windowId } = useNavigationOwner();
  const buildScope = globalScopeKey(account, profile, windowId);
  const buildThreads = useBuildThreads(buildScope);
  const repos = useRepositoryRegistry(buildScope);
  const botsById = useBotsStore((state) => state.botsById);
  const botWaiting = useBotChats((state) => state.waiting);
  const workflows = useListStore((state) => state.lists.overview?.workflows);
  const browserTabs = useBrowserTabs((state) => state.tabs);
  const inbox = useInboxState();

  const repoById = useMemo(() => new Map(repos.map((repo) => [repo.id, repo])), [repos]);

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

  // Drill-down: Switch Space
  const switchSpaceHit = useMemo<SearchHit | null>(() => {
    if (!spaces.length) return null;
    const currentName = space ? spaceNavigationName(space) : undefined;
    return {
      id: "drilldown:switch-space",
      kind: "commands",
      also: ["space"],
      group: "Commands",
      title: "Switch Space",
      detail: currentName,
      icon: icon(Galaxy),
      shortcutId: "app.switch_space",
      match: words ? fieldScore(words, "Switch Space", "change space", "spaces", currentName ?? "") : 10,
      drilldown: {
        id: "switch-space",
        label: "Switch Space",
        placeholder: "Choose a Space",
        icon: icon(Galaxy),
        items: (filter) =>
          spaces
            .map((candidate) => {
              const name = spaceNavigationName(candidate);
              const score = filter ? fieldScore(filter, name) : candidate.id === spaceId ? 2 : 1;
              return { candidate, name, score };
            })
            .filter(({ score }) => score > 0)
            .sort((a, b) => b.score - a.score)
            .map(({ candidate, name, score }) => ({
              id: `space-pick:${candidate.id}`,
              kind: "space" as const,
              group: "Spaces",
              title: name,
              detail: candidate.id === spaceId ? "Current" : undefined,
              checked: candidate.id === spaceId,
              icon: icon(Galaxy),
              match: score,
              open: () => {
                if (candidate.id !== spaceId) shellSwitchSpace(candidate.id);
              },
            })),
      },
      open: () => undefined,
    };
  }, [spaces, space, spaceId, words]);

  // Drill-down: New thread in folder
  const newThreadInHit = useMemo<SearchHit | null>(() => {
    const visibleRepos = repos.filter((repo) => !repo.hidden);
    if (!visibleRepos.length) return null;
    return {
      id: "drilldown:new-thread-in",
      kind: "commands",
      also: ["workspaces"],
      group: "Commands",
      title: "New thread in",
      detail: "Pick folder",
      icon: icon(Plus),
      match: words ? fieldScore(words, "New thread in", "start thread", "new build chat", "folder") : 9,
      drilldown: {
        id: "new-thread-in",
        label: "New thread in",
        placeholder: "Choose a project folder",
        icon: icon(Folder),
        items: (filter) =>
          visibleRepos
            .map((repo) => ({
              repo,
              score: filter ? fieldScore(filter, repo.name, repo.path) : repo.pinned ? 2 : 1,
            }))
            .filter(({ score }) => score > 0)
            .sort((a, b) => b.score - a.score)
            .map(({ repo, score }) => ({
              id: `new-thread-repo:${repo.id}`,
              kind: "workspaces" as const,
              group: "Projects",
              title: repo.name,
              detail: repo.path,
              icon: icon(Folder),
              match: score,
              open: () => {
                const thread = createBuildThread(buildScope, {
                  folderId: repo.id,
                  folderPath: repo.path,
                  engine: defaultBuildEngine(buildScope),
                });
                openRoute(buildThreadPath(thread.id));
              },
            })),
      },
      open: () => undefined,
    };
  }, [repos, buildScope, openRoute, words]);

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
      const match = typed ? fieldScore(words, place.label, place.detail ?? "", ...(place.keywords ?? [])) : 1;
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

    // Build threads
    for (const thread of buildThreads) {
      if (thread.archived) continue;
      const folderLabel =
        repoById.get(thread.folderId)?.name ||
        thread.folderName ||
        thread.folderPath.split(/[\\/]/).filter(Boolean).pop() ||
        "";
      const labelWords = (thread.labels ?? []).map((l) => l.name);
      const match = typed
        ? fieldScore(words, thread.title, folderLabel, thread.worktreeBranch ?? "", ...labelWords)
        : thread.pinned
          ? 2
          : 1;
      if (!match) continue;
      const route = buildThreadPath(thread.id);
      const liveDot = waitingThreadRoutes.get(route);
      hits.push({
        id: `build-thread:${thread.id}`,
        kind: "workspaces",
        also: ["all" as SearchKind],
        group: "Build threads",
        title: thread.title,
        detail: [folderLabel, thread.worktreeBranch].filter(Boolean).join(", "),
        dot: liveDot,
        icon: icon(MessageSquare),
        updatedAt: thread.updatedAt ? new Date(thread.updatedAt).toISOString() : undefined,
        match: thread.pinned ? match + 100 : match,
        preview: {
          facts: [
            ...(folderLabel ? [{ label: "Project", value: folderLabel }] : []),
            ...(thread.worktreeBranch ? [{ label: "Branch", value: thread.worktreeBranch }] : []),
            ...(thread.engine ? [{ label: "Agent", value: thread.engine }] : []),
            ...(liveDot
              ? [{ label: "Status", value: liveDot === "waiting" ? "Waiting on you" : "Working" }]
              : []),
            ...(thread.updatedAt
              ? [{ label: "Updated", value: new Date(thread.updatedAt).toLocaleString() }]
              : []),
          ],
        },
        actions: () => [
          {
            id: "pin-thread",
            label: thread.pinned ? "Unpin thread" : "Pin thread",
            mark: icon(thread.pinned ? PinOff : Pin),
            run: () => updateBuildThread(buildScope, thread.id, { pinned: !thread.pinned }),
          },
          ...(thread.worktreeBranch
            ? [
                {
                  id: "copy-branch",
                  label: "Copy branch name",
                  mark: icon(Copy),
                  run: async () => {
                    await navigator.clipboard.writeText(thread.worktreeBranch!);
                  },
                },
              ]
            : []),
          {
            id: "archive-thread",
            label: "Archive thread",
            mark: icon(Archive),
            run: () => archiveBuildThread(buildScope, thread.id),
          },
        ],
        open: () => openRoute(route),
        openIn: (place) => openIn(route, place),
      });
    }

    // Bots
    for (const bot of Object.values(botsById)) {
      if (bot.disabledAt || bot.archived) continue;
      const job = bot.card?.job ?? "";
      const match = typed ? fieldScore(words, bot.name, job, bot.deviceName, "bot") : 1;
      if (!match) continue;
      const route = botsPath({ bot: bot.botId });
      const isWaiting = botWaitingIds.has(bot.botId);
      hits.push({
        id: `bot:${bot.botId}`,
        kind: "workspaces",
        also: ["all"],
        group: "Bots",
        title: bot.name,
        detail: isWaiting ? "Needs you" : bot.deviceName || "Bot",
        dot: isWaiting ? "waiting" : undefined,
        icon: icon(Bot),
        updatedAt: bot.updatedAt ? new Date(bot.updatedAt).toISOString() : undefined,
        match: isWaiting ? match + 50 : match,
        preview: {
          quote: job ? [{ text: job, marked: false }] : undefined,
          facts: [
            { label: "Kind", value: bot.isLead ? "Lead Bot" : "Bot" },
            ...(bot.deviceName ? [{ label: "Computer", value: bot.deviceName }] : []),
            ...(bot.card?.provider ? [{ label: "Agent", value: bot.card.provider }] : []),
            ...(isWaiting ? [{ label: "Status", value: "Waiting on you" }] : []),
          ],
        },
        open: () => openRoute(route),
        openIn: (place) => openIn(route, place),
      });
    }

    // Automations / Workflows
    for (const wf of workflows ?? []) {
      const match = typed ? fieldScore(words, wf.name, wf.description ?? "", "automation", "workflow") : kind === "workspaces" ? 1 : 0;
      if (!match) continue;
      const route = workflowsPath({ view: "workflow", id: wf.id });
      const stateLabel = wf.live !== null ? (wf.paused ? "Paused" : "Live") : "Draft";
      hits.push({
        id: `workflow:${wf.id}`,
        kind: "workspaces",
        also: ["all"],
        group: "Automations",
        title: wf.name,
        detail: stateLabel,
        icon: icon(CalendarClock),
        updatedAt: wf.updatedAt ? new Date(wf.updatedAt).toISOString() : undefined,
        match,
        preview: {
          quote: wf.description ? [{ text: wf.description, marked: false }] : undefined,
          facts: [
            { label: "State", value: stateLabel },
            ...(wf.updatedAt
              ? [{ label: "Updated", value: new Date(wf.updatedAt).toLocaleString() }]
              : []),
          ],
        },
        open: () => openRoute(route),
        openIn: (place) => openIn(route, place),
      });
    }

    // Build Projects (searchable when typed or in Build scope)
    if (typed || kind === "workspaces") {
      for (const repo of repos) {
        if (repo.hidden) continue;
        const match = typed ? fieldScore(words, repo.name, repo.path, "project", "folder") : 0.5;
        if (!match) continue;
        hits.push({
          id: `project:${repo.id}`,
          kind: "workspaces",
          also: ["files"],
          group: "Projects",
          title: repo.name,
          detail: "New thread",
          icon: icon(Folder),
          match,
          preview: {
            facts: [
              { label: "Path", value: repo.path },
              { label: "Action", value: "Start a new thread in Build" },
            ],
          },
          open: () => {
            const thread = createBuildThread(buildScope, {
              folderId: repo.id,
              folderPath: repo.path,
              engine: defaultBuildEngine(buildScope),
            });
            openRoute(buildThreadPath(thread.id));
          },
        });
      }
    }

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

    // Open pane tabs
    if (jump?.tabs?.length) {
      for (const tab of jump.tabs) {
        if (tab.placeholder || !tab.title) continue;
        const match = typed ? fieldScore(words, tab.title, tab.route) : kind === "tabs" ? 2 : 1;
        if (!match) continue;
        hits.push({
          id: `open-tab:${tab.id}`,
          kind: "tabs",
          also: ["all"],
          group: "Open tabs",
          title: tab.title,
          detail: tab.id === jump.current ? "Active tab" : "Tab",
          icon: icon(Layers),
          updatedAt: tab.lastFocusedAt ? new Date(tab.lastFocusedAt).toISOString() : undefined,
          match,
          open: () => openRoute(tab.route),
          openIn: (place) => openIn(tab.route, place),
        });
      }
    }

    // Open Browser tabs (non-private only, per AGENTS.md)
    if (browserAvailable()) {
      for (const tab of browserTabs) {
        if (tab.private) continue;
        const label = tab.name || tab.title || hostOfUrl(tab.url) || tab.url;
        const host = hostOfUrl(tab.url);
        const match = typed ? fieldScore(words, label, host, tab.url) : kind === "tabs" ? 1.5 : 0.8;
        if (!match) continue;
        hits.push({
          id: `browser-tab:${tab.id}`,
          kind: "tabs",
          also: ["all"],
          group: "Browser tabs",
          title: label,
          detail: host || "Browser",
          icon: icon(Globe),
          updatedAt: tab.usedAt ? new Date(tab.usedAt).toISOString() : undefined,
          match,
          link: tab.url,
          preview: {
            facts: [
              ...(host ? [{ label: "Site", value: host }] : []),
              { label: "Address", value: tab.url },
              { label: "Profile", value: "Browser" },
            ],
          },
          open: () => {
            showTab(tab.id);
            openRoute("/browser");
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
    repoById,
    repos,
    botsById,
    botWaitingIds,
    workflows,
    spaces,
    spaceId,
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

  const hits = useMemo(() => {
    const now = Date.now();
    const all = [...(context.personalFiles ?? []), ...local, ...remote.hits];
    return rankHits(all, kind, words, uses, context.here, now).ranked;
  }, [local, remote.hits, kind, uses, words, context.here, context.personalFiles]);

  // Curated 100% keyboard-navigable zero-query layout:
  // Needs you -> Quick actions / Pinned -> Recent -> Go to
  const zeroGroups = useMemo<[string, SearchHit[]][]>(() => {
    if (!enabled || words || kind !== "all") return [];
    const groups: [string, SearchHit[]][] = [];

    if (needsYouHits.length) {
      groups.push(["Needs you", needsYouHits.slice(0, 3)]);
    }

    const pinned = local.filter((hit) => hit.group === "Pinned commands");
    const quick: SearchHit[] = [
      ...pinned,
      ...(newThreadInHit ? [newThreadInHit] : []),
      ...(switchSpaceHit ? [switchSpaceHit] : []),
    ].slice(0, 4);
    if (quick.length) {
      groups.push(["Quick actions", quick]);
    }

    const recents = hits
      .filter(
        (hit) =>
          hit.group === "Build threads" ||
          hit.group === "Bots" ||
          hit.group === "Browser tabs" ||
          hit.group === "Space",
      )
      .slice(0, 5);
    if (recents.length) {
      groups.push(["Recent", recents]);
    }

    const goTo = local.filter((hit) => hit.group === "Go to");
    if (goTo.length) {
      groups.push(["Go to", goTo]);
    }

    return groups;
  }, [enabled, words, kind, needsYouHits, local, hits, newThreadInHit, switchSpaceHit]);

  return {
    hits,
    zeroGroups,
    waiting:
      kind !== "workspaces" &&
      kind !== "tabs" &&
      kind !== "commands" &&
      (remote.waiting || gallery.loading || (words.length > 0 && found.loading)),
  };
}
