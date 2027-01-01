import { extensionFacts, kindLabel } from "@misty/agent-kit/extensions/extensionItems";
import type { ListedExtension } from "@misty/agent-kit/extensions/extensionRequests";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { artifactTypeLabel } from "@misty/core/files/libraryList";
import { chatLink, libraryLink } from "@misty/live/spaces/spaceLinks";
import { taskLink } from "@misty/core/tasks/taskCopy";
import { taskPriorityName, taskStatusName } from "@misty-ui/shared/tasks";
import { excerpt, fieldScore, matchScore } from "@misty/core/search/searchRank";
import { AgentLogo } from "@misty-ui/mobile";
import {
  Blocks,
  Bot,
  Calendar,
  Folder,
  FolderKanban,
  FolderPlus,
  GitPullRequest,
  Hash,
  LibraryBig,
  ListChecks,
  Network,
  PanelsTopLeft,
  Settings,
  Users,
  Zap,
} from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { BotFace } from "@/features/bots/BotRow";
import { ChatFace, Face } from "@/features/spaces/chats/Face";
import { ExtensionMark } from "@/features/hub/extensions/ExtensionsScreen";
import { sizeText } from "@/features/library/kinds";
import { conversationOf } from "@/state/chatStore";
import { useBots } from "@/state/botStore";
import { chatName, isDirect, me, useChats } from "@/state/chatStore";
import { changedAt, latest, useLibrary, versionCount } from "@/state/libraryStore";
import { useSearchUses } from "@/state/searchStore";
import { useShared } from "@/state/sharedStore";
import { openDirect } from "@/state/spaceStore";
import { isBotThread, useStore } from "@/state/store";
import { useTasks } from "@/state/taskStore";
import { useWorkspaceList } from "@/state/workspaceStore";
import { goHome } from "@/app/shell/goHome";
import type { PagesNavigation } from "@/app/shell/pages";
import { hubPages, settingsPages, type SettingsPageName } from "@/app/shell/settingsPages";
import { TaskMark, fileMark, glyph, type PhoneHit } from "./hits";

const places = [
  {
    page: "Workspaces",
    label: "Workspaces",
    icon: PanelsTopLeft,
    keywords: "repositories folders computers",
  },
  {
    page: "Inbox",
    label: "Pull requests and issues",
    icon: GitPullRequest,
    keywords: "github gitlab review inbox projects",
  },
  { page: "Tasks", label: "Tasks", icon: ListChecks, keywords: "issues board todo work" },
  { page: "Library", label: "Library", icon: LibraryBig, keywords: "files notes pages notebooks documents" },
  { page: "Teams", label: "Teams", icon: FolderKanban, keywords: "tasks" },
  { page: "Calendar", label: "Calendar", icon: Calendar, keywords: "week day plan schedule due" },
  {
    page: "Triggers",
    label: "Automations",
    icon: Zap,
    keywords:
      "triggers workflows schedule github linear slack sentry start by itself missed replies waiting",
  },
  {
    page: "Swarms",
    label: "Swarms",
    icon: Network,
    keywords: "coordinator chats together parallel team plan",
  },
  {
    page: "Hub",
    label: "Hub",
    icon: Blocks,
    keywords: "extensions agents devices computers server",
  },
  { page: "Settings", label: "Settings", icon: Settings, keywords: "account" },
  {
    page: "AddWorkspace",
    label: "Add a workspace",
    icon: FolderPlus,
    keywords: "clone repository folder new",
  },
  { page: "NewTeam", label: "New team", icon: FolderKanban, keywords: "tasks" },
  { page: "NewBot", label: "New Bot", icon: Bot, keywords: "agent" },
  { page: "BotGroups", label: "Bot groups", icon: Users, keywords: "agents together" },
] as const;

type Installed = { computerId: string; item: ListedExtension };

/** Skills and MCP servers are kept only on the computers that use them, so the awake ones are asked. */
function useInstalled(open: boolean) {
  const awake = useStore((state) =>
    state.computers.flatMap((item) => (item.online ? [item.id] : [])).join("\n"),
  );
  const [installed, setInstalled] = useState<Installed[]>([]);
  useEffect(() => {
    if (!open) return;
    let live = true;
    const ids = awake.split("\n").filter(Boolean);
    void Promise.allSettled(
      ids.map(async (computerId) => {
        const { items } = await askApp(computerId, "extensions.list", {});
        return items.flatMap((item) =>
          item.installed && !item.builtin ? [{ computerId, item }] : [],
        );
      }),
    ).then((answers) => {
      if (live)
        setInstalled(
          answers.flatMap((answer) => (answer.status === "fulfilled" ? answer.value : [])),
        );
    });
    return () => {
      live = false;
    };
  }, [awake, open]);
  return installed;
}

/** What this phone already knows, found by name and by what is written in it. */
export function useLocalHits(open: boolean, words: string): PhoneHit[] {
  const { conversations, workspaces, computers } = useStore();
  const { chats, people, spaces, spaceId } = useChats();
  const bots = useBots((state) => state.bots);
  const shared = useShared((state) => state.bySpace);
  const { tasks, teams } = useTasks();
  const files = useLibrary((state) => state.files);
  const uses = useSearchUses((state) => state.uses);
  const placed = useWorkspaceList((state) => state.spaces);
  const installed = useInstalled(open);
  useEffect(() => {
    if (!open) return;
    if (!useTasks.getState().ready) void useTasks.getState().load();
    if (!useWorkspaceList.getState().loaded) void useWorkspaceList.getState().load();
  }, [open]);

  return useMemo(() => {
    if (!open) return [];
    const hits: PhoneHit[] = [];
    /** With nothing typed, only what has a time or was opened from here before is worth a row. */
    const add = (
      hit: Omit<PhoneHit, "match" | "excerpt">,
      text = "",
      ...also: (string | undefined)[]
    ) => {
      const match = words
        ? fieldScore(words, hit.title, text, hit.detail, ...also)
        : hit.updatedAt || uses[hit.id]
          ? 1
          : 0;
      if (!match) return;
      const inside = words && text && !matchScore(hit.title, words) && matchScore(text, words);
      hits.push({ ...hit, match, excerpt: inside ? excerpt(text, words) : undefined });
    };
    const go = (act: (navigation: PagesNavigation) => void) => () => act;
    const computerName = (id: string) => computers.find((item) => item.id === id)?.name;
    const spaceName = (id: string | undefined) => spaces.find((item) => item.id === id)?.name;
    /** Opening something of another Space switches to it, so its row says which. */
    const elsewhere = (id: string | undefined) => (id === spaceId ? undefined : spaceName(id));

    for (const item of conversations) {
      if (isBotThread(item)) continue;
      const workspace = workspaces.find((each) => each.id === item.workspace_id)?.name;
      add(
        {
          id: `conversation:${item.id}`,
          kind: "workspaces",
          group: "Work",
          title: item.title,
          detail: [workspace, computerName(item.device_id), elsewhere(placed[item.workspace_id])]
            .filter(Boolean)
            .join(" · "),
          updatedAt: item.updated_at,
          mark: <AgentLogo agent={item.engine_id} size={21} />,
          open: go((navigation) => navigation.navigate("Conversation", { id: item.id })),
        },
        "",
        item.branch,
      );
    }
    for (const item of workspaces)
      add({
        id: `workspace:${item.id}`,
        kind: "workspaces",
        group: "Workspaces",
        title: item.name,
        detail: [
          computerName(item.computerId),
          item.leftSpace ? `From ${item.leftSpace}` : elsewhere(item.spaceId),
        ]
          .filter(Boolean)
          .join(" · "),
        mark: glyph(Folder),
        open: go((navigation) => navigation.navigate("Workspace", { id: item.id })),
      });
    for (const [space, items] of Object.entries(shared))
      for (const item of items)
        if (!item.archived_at)
          add({
            id: `shared:${item.id}`,
            kind: "workspaces",
            group: "Workspaces",
            title: item.name,
            detail: ["Shared", elsewhere(space)].filter(Boolean).join(" · "),
            mark: glyph(Users),
            open: go((navigation) =>
              navigation.navigate("SharedWorkspace", { spaceId: space, id: item.id }),
            ),
          });
    for (const bot of bots)
      add({
        id: `bot:${bot.id}`,
        kind: "chats",
        also: ["workspaces"],
        group: "Bots",
        title: bot.name,
        detail:
          (bot.default_device_id ? computerName(bot.default_device_id) : undefined) ??
          "No computer",
        mark: <BotFace bot={bot} />,
        open: go((navigation) => navigation.navigate("Conversation", { id: bot.thread_id })),
      });

    for (const chat of chats) {
      // One person is found under People.
      if (chat.kind === "voice" || chat.kind === "direct") continue;
      add(
        {
          id: `chat:${chat.id}`,
          kind: "chats",
          group: "Social",
          title: chatName(chat, people),
          detail: spaceName(chat.spaceId),
          link: chatLink(chat.spaceId, { conversationId: conversationOf(chat) || undefined }),
          mark: isDirect(chat) ? <ChatFace chat={chat} people={people} size="sm" /> : glyph(Hash),
          open: go((navigation) => navigation.navigate("Chat", { id: chat.id })),
        },
        chat.topic,
      );
    }
    const inside = spaces.find((item) => item.id === spaceId)?.memberIds ?? [];
    for (const person of people) {
      if (person.id === me || person.ownerId || !inside.includes(person.id)) continue;
      add({
        id: `person:${person.id}`,
        kind: "chats",
        group: "People",
        title: person.name,
        detail: person.line,
        mark: <Face person={person} size="sm" presence />,
        open: async () => {
          const id = await openDirect([person.id]);
          return (navigation) => navigation.navigate("Chat", { id });
        },
      });
    }

    for (const task of tasks) {
      if (task.archived_at) continue;
      add(
        {
          id: `task:${task.id}`,
          kind: "space",
          group: "Tasks",
          title: `${task.key} ${task.title}`,
          detail: spaceName(task.space_id),
          updatedAt: task.updated_at,
          mark: <TaskMark id={task.id} />,
          link: taskLink(task),
          facts: [
            { label: "Status", value: taskStatusName(task.status) },
            { label: "Priority", value: taskPriorityName(task.priority) },
            ...(task.assignee_user_id
              ? [
                  {
                    label: "Assignee",
                    value:
                      people.find((person) => person.id === task.assignee_user_id)?.name ??
                      "Someone",
                  },
                ]
              : []),
            ...(task.due_on ? [{ label: "Due", value: task.due_on }] : []),
          ],
          open: go((navigation) =>
            navigation.navigate("Task", { id: task.id, spaceId: task.space_id }),
          ),
        },
        task.description,
      );
    }
    for (const file of files) {
      const kind = artifactTypeLabel({ name: file.name, mime: file.mime ?? "" });
      const team = teams.find((item) => item.id === file.projectId)?.name;
      add(
        {
          id: `library:${file.id}`,
          kind: "space",
          also: ["files"],
          group: "Library",
          title: file.name,
          detail: spaceName(file.spaceId),
          updatedAt: new Date(changedAt(file)).toISOString(),
          mark: fileMark(file.name),
          link: libraryLink(file.spaceId, file.id),
          facts: [
            { label: "Kind", value: kind },
            ...(team ? [{ label: "Team", value: team }] : []),
            { label: "Size", value: sizeText(latest(file).size) },
            { label: "Versions", value: String(versionCount(file)) },
          ],
          open: go((navigation) => navigation.navigate("File", { id: file.id })),
        },
        "",
        kind,
        team,
      );
    }
    for (const { item, computerId } of installed)
      add(
        {
          id: `extension:${computerId}:${item.id}`,
          kind: "settings",
          group: "Skills and MCP servers",
          title: item.name,
          detail: computerName(computerId),
          mark: <ExtensionMark item={item} />,
          open: go((navigation) => navigation.navigate("Extension", { computerId, id: item.id })),
        },
        "",
        kindLabel(item.kind),
        extensionFacts(item),
        item.description,
      );
    for (const { page, label, icon, keywords } of places)
      add(
        {
          id: `page:${page}`,
          kind: "settings",
          group: "Go to",
          title: label,
          mark: glyph(icon),
          open: go((navigation) => navigation.navigate(page)),
        },
        "",
        keywords,
      );
    add(
      {
        id: "page:Bots",
        kind: "settings",
        group: "Go to",
        title: "Bots",
        mark: glyph(Bot),
        open: go((navigation) => goHome(navigation, "build")),
      },
      "",
      "agents",
    );
    for (const page of Object.keys(hubPages) as (keyof typeof hubPages)[]) {
      const { label, icon, keywords } = hubPages[page];
      add(
        {
          id: `page:${page}`,
          kind: "settings",
          group: "Hub",
          title: label,
          mark: glyph(icon),
          open: go((navigation) => navigation.navigate(page)),
        },
        "",
        keywords,
      );
    }
    for (const page of Object.keys(settingsPages) as SettingsPageName[]) {
      const { label, icon, keywords } = settingsPages[page];
      add(
        {
          id: `page:${page}`,
          kind: "settings",
          group: "Settings",
          title: label,
          mark: glyph(icon),
          open: go((navigation) => navigation.navigate(page)),
        },
        "",
        keywords,
      );
    }
    return hits;
  }, [
    bots,
    chats,
    computers,
    conversations,
    files,
    installed,
    open,
    people,
    placed,
    shared,
    spaceId,
    spaces,
    tasks,
    teams,
    uses,
    words,
    workspaces,
  ]);
}
