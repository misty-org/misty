import {
  Archive,
  ArchiveRestore,
  Bot,
  CalendarClock,
  Copy,
  Folder,
  Galaxy,
  Globe,
  Layers,
  MessageSquare,
  Pin,
  PinOff,
  Plus,
} from "lucide-react";
import { showTab, type useBrowserTabs } from "@/features/browser";
import { fieldScore } from "@/features/search";
import { spaceNavigationName, type useSpacesStore } from "@/features/spaces";
import { browserAvailable } from "@/shared/platform/os";
import { shellSwitchSpace } from "@/shell/shellNavigationPort";
import {
  archiveBuildThread,
  buildThreadPath,
  createBuildThread,
  defaultBuildEngine,
  restoreBuildThread,
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import type { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import { botsPath } from "@/desktop/shell/DesktopLayout/bots/botChats";
import type { useBotsStore } from "@/features/sessions";
import type { useListStore } from "@/desktop/shell/DesktopLayout/workflows/workflowLists";
import { workflowsPath } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";
import type { QuickOpenSource } from "./quickOpen";
import { icon } from "./SearchIcons";
import type { OpenIn, SearchHit, SearchKind } from "./searchTypes";

type Spaces = ReturnType<typeof useSpacesStore.getState>["spaces"];
type Repos = ReturnType<typeof useRepositoryRegistry>;

type Workflows = NonNullable<
  ReturnType<typeof useListStore.getState>["lists"]["overview"]
>["workflows"];

interface Asked {
  words: string;
  kind: SearchKind;
  openRoute(route: string): void;
  openIn(route: string, place: OpenIn): void;
}

/** Goes on to a list of the person's Spaces. */
export function switchSpace({
  words,
  spaces,
  space,
}: {
  words: string;
  spaces: Spaces;
  space?: Spaces[number];
}): SearchHit | null {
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
    match: words
      ? fieldScore(words, "Switch Space", "change space", "spaces", currentName ?? "")
      : 10,
    drilldown: {
      id: "switch-space",
      label: "Switch Space",
      placeholder: "Choose a Space",
      icon: icon(Galaxy),
      items: (filter) =>
        spaces
          .map((candidate) => {
            const name = spaceNavigationName(candidate);
            const score = filter ? fieldScore(filter, name) : candidate.id === space?.id ? 2 : 1;
            return { candidate, name, score };
          })
          .filter(({ score }) => score > 0)
          .sort((a, b) => b.score - a.score)
          .map(({ candidate, name, score }) => ({
            id: `space-pick:${candidate.id}`,
            kind: "space" as const,
            group: "Spaces",
            title: name,
            detail: candidate.id === space?.id ? "Current" : undefined,
            checked: candidate.id === space?.id,
            icon: icon(Galaxy),
            match: score,
            open: () => {
              if (candidate.id !== space?.id) shellSwitchSpace(candidate.id);
            },
          })),
    },
    open: () => undefined,
  };
}

/** Goes on to a list of Build's folders, and starts a thread in the picked one. */
export function newThreadIn({
  words,
  repos,
  buildScope,
  openRoute,
}: Pick<Asked, "words" | "openRoute"> & { repos: Repos; buildScope: string }): SearchHit | null {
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
    match: words
      ? fieldScore(words, "New thread in", "start thread", "new build chat", "folder")
      : 9,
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
}

/** Build's threads, Bots, workflows and folders. */
export function workHits({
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
}: Asked & {
  buildScope: string;
  /** Archived ones too, which are found only by typing. */
  buildThreads: readonly BuildThread[];
  repos: Repos;
  botsById: ReturnType<typeof useBotsStore.getState>["botsById"];
  botWaitingIds: ReadonlySet<string>;
  workflows: Workflows | undefined;
  waitingThreadRoutes: ReadonlyMap<string, "waiting" | "working">;
}): SearchHit[] {
  const hits: SearchHit[] = [];
  const typed = words.length > 0;
  const repoById = new Map(repos.map((repo) => [repo.id, repo]));

  // Build threads
  for (const thread of buildThreads) {
    if (thread.archived && !typed) continue;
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
    const bringBack = () => {
      if (thread.archived) restoreBuildThread(buildScope, thread.id);
    };
    hits.push({
      id: `build-thread:${thread.id}`,
      kind: "workspaces",
      also: ["all" as SearchKind],
      group: thread.archived ? "Archived threads" : "Build threads",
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
          label: thread.archived ? "Restore thread" : "Archive thread",
          mark: icon(thread.archived ? ArchiveRestore : Archive),
          run: () =>
            thread.archived ? bringBack() : archiveBuildThread(buildScope, thread.id),
        },
      ],
      open: () => {
        bringBack();
        openRoute(route);
      },
      openIn: (place) => {
        bringBack();
        openIn(route, place);
      },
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
    const match = typed
      ? fieldScore(words, wf.name, wf.description ?? "", "automation", "workflow")
      : kind === "workspaces"
        ? 1
        : 0;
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
  return hits;
}

function hostOfUrl(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}

/** The tabs open in this window, and in the browser. */
export function tabHits({
  words,
  kind,
  jump,
  browserTabs,
  openRoute,
  openIn,
}: Asked & {
  jump?: QuickOpenSource;
  browserTabs: ReturnType<typeof useBrowserTabs.getState>["tabs"];
}): SearchHit[] {
  const hits: SearchHit[] = [];
  const typed = words.length > 0;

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
  return hits;
}
