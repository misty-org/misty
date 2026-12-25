import { extensionFacts, kindLabel } from "@misty/work/extensions/extension_items";
import type { ListedExtension } from "@misty/work/extensions/extension_requests";
import { askApp } from "@misty/work/host/app_requests";
import { artifactTypeLabel } from "@misty/work/files/library_list";
import { chatLink, libraryLink } from "@misty/work/spaces/space_links";
import { taskLink } from "@misty/work/tasks/task_copy";
import { taskPriorityName, taskStatusName } from "@misty/ui/tasks";
import { excerpt, fieldScore, matchScore } from "@misty/work/search/search_rank";
import { Mark } from "@misty/ui-native";
import { Bot, Brain, Calendar, Folder, FolderKanban, FolderPlus, GitPullRequest, Hash, PanelsTopLeft, Settings, ShieldAlert, Users } from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { BotFace } from "@/bots/BotRow";
import { ChatFace, Face } from "@/chats/Face";
import { ExtensionMark } from "@/extensions/ExtensionsScreen";
import { sizeText } from "@/library/kinds";
import { conversationOf } from "@/model/chat_store";
import { useFilePlaces } from "@/places/file_places";
import { useBots } from "@/model/bot_store";
import { chatName, isDirect, me, useChats } from "@/model/chat_store";
import { changedAt, latest, useLibrary, versionCount } from "@/model/library_store";
import { useMemory } from "@/model/memory_store";
import { useSearchUses } from "@/model/search_store";
import { openDirect } from "@/model/space_store";
import { isBotThread, useStore } from "@/model/store";
import { useTasks } from "@/model/task_store";
import { useWorkspaceList } from "@/model/workspace_store";
import type { PagesNavigation } from "@/shell/pages";
import { settingsPages, type SettingsPageName } from "@/shell/settings_pages";
import { phoneWord } from "@/shell/this_phone";
import { TaskMark, fileMark, glyph, type PhoneHit } from "./hits";

const places = [
  { page: "Workspaces", label: "Workspaces", icon: PanelsTopLeft, keywords: "repositories folders computers" },
  { page: "Inbox", label: "Pull requests and issues", icon: GitPullRequest, keywords: "github gitlab review inbox projects" },
  { page: "Calendar", label: "Calendar", icon: Calendar, keywords: "week day plan schedule due" },
  { page: "Projects", label: "Projects", icon: FolderKanban, keywords: "tasks" },
  { page: "Settings", label: "Settings", icon: Settings, keywords: "account" },
  { page: "DeviceTrust", label: "Device trust & Stop all Bots", icon: ShieldAlert, keywords: "confirm revoke stop bots" },
  { page: "AddWorkspace", label: "Add a workspace", icon: FolderPlus, keywords: "clone repository folder new" },
  { page: "NewProject", label: "New project", icon: FolderKanban, keywords: "tasks" },
  { page: "BotEditor", label: "New Bot", icon: Bot, keywords: "agent" },
  { page: "BotGroups", label: "Bot groups", icon: Users, keywords: "agents together" },
  { page: "MemoryEditor", label: "New memory", icon: Brain, keywords: "remember" },
] as const;

const placeDetails = { computer: "On your computer", misty: `On this ${phoneWord}`, picked: `On this ${phoneWord}`, photos: `On this ${phoneWord}`, storage: "Storage account" } as const;

type Installed = { computerId: string; item: ListedExtension };

/** Skills and MCP servers are kept only on the computers that use them, so the awake ones are asked. */
function useInstalled(open: boolean) {
  const awake = useStore((state) => state.computers.flatMap((item) => (item.online ? [item.id] : [])).join("\n"));
  const [installed, setInstalled] = useState<Installed[]>([]);
  useEffect(() => {
    if (!open) return;
    let live = true;
    const ids = awake.split("\n").filter(Boolean);
    void Promise.allSettled(
      ids.map(async (computerId) => {
        const { items } = await askApp(computerId, "extensions.list", {});
        return items.flatMap((item) => (item.installed && !item.builtin ? [{ computerId, item }] : []));
      }),
    ).then((answers) => {
      if (live) setInstalled(answers.flatMap((answer) => (answer.status === "fulfilled" ? answer.value : [])));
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
  const { tasks, projects } = useTasks();
  const { places: filePlaces } = useFilePlaces();
  const files = useLibrary((state) => state.files);
  const { files: memoryFiles, load: loadMemory } = useMemory();
  const uses = useSearchUses((state) => state.uses);
  const installed = useInstalled(open);
  useEffect(() => {
    if (!open) return;
    void loadMemory();
    if (!useTasks.getState().ready) void useTasks.getState().load();
    if (!useWorkspaceList.getState().loaded) void useWorkspaceList.getState().load();
  }, [loadMemory, open]);

  return useMemo(() => {
    if (!open) return [];
    const hits: PhoneHit[] = [];
    /** With nothing typed, only what has a time or was opened from here before is worth a row. */
    const add = (hit: Omit<PhoneHit, "match" | "excerpt">, text = "", ...also: (string | undefined)[]) => {
      const match = words ? fieldScore(words, hit.title, text, hit.detail, ...also) : hit.updatedAt || uses[hit.id] ? 1 : 0;
      if (!match) return;
      const inside = words && text && !matchScore(hit.title, words) && matchScore(text, words);
      hits.push({ ...hit, match, excerpt: inside ? excerpt(text, words) : undefined });
    };
    const go = (act: (navigation: PagesNavigation) => void) => () => act;
    const computerName = (id: string) => computers.find((item) => item.id === id)?.name;
    const spaceName = (id: string) => spaces.find((item) => item.id === id)?.name;

    for (const item of conversations) {
      if (isBotThread(item)) continue;
      const workspace = workspaces.find((each) => each.id === item.workspace_id)?.name;
      add(
        {
          id: `conversation:${item.id}`,
          kind: "workspaces",
          group: "Work",
          title: item.title,
          detail: [workspace, computerName(item.device_id)].filter(Boolean).join(" · "),
          updatedAt: item.updated_at,
          mark: <Mark of={`engine:${item.engine_id}`} size={21} />,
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
        detail: computerName(item.computerId),
        mark: glyph(Folder),
        elsewhere: { label: "Open in Editor", go: (navigation) => navigation.navigate("Editor", { workspaceId: item.id }) },
        open: go((navigation) => navigation.navigate("Workspace", { id: item.id })),
      });
    for (const bot of bots)
      add({
        id: `bot:${bot.id}`,
        kind: "chats",
        also: ["workspaces"],
        group: "Bots",
        title: bot.name,
        detail: (bot.default_device_id ? computerName(bot.default_device_id) : undefined) ?? "Choose per run",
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
          group: "Chats",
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
            ...(task.assignee_user_id ? [{ label: "Assignee", value: people.find((person) => person.id === task.assignee_user_id)?.name ?? "Someone" }] : []),
            ...(task.due_on ? [{ label: "Due", value: task.due_on }] : []),
          ],
          open: go((navigation) => navigation.navigate("Task", { id: task.id, spaceId: task.space_id })),
        },
        task.description,
      );
    }
    for (const file of files) {
      const kind = artifactTypeLabel({ name: file.name, mime: file.mime ?? "" });
      const project = projects.find((item) => item.id === file.projectId)?.name;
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
            ...(project ? [{ label: "Project", value: project }] : []),
            { label: "Size", value: sizeText(latest(file).size) },
            { label: "Versions", value: String(versionCount(file)) },
          ],
          open: go((navigation) => navigation.navigate("File", { id: file.id })),
        },
        "",
        kind,
        project,
      );
    }
    for (const place of filePlaces)
      add({
        id: `place:${place.id}`,
        kind: "files",
        group: "Places in Files",
        title: place.name,
        detail: placeDetails[place.kind],
        mark: glyph(Folder),
        open: go((navigation) => navigation.navigate("Place", { placeId: place.id })),
      });

    for (const file of memoryFiles)
      add(
        {
          id: `memory:${file.id}`,
          kind: "settings",
          group: "Memory",
          title: file.path.split("/").pop() || file.path,
          detail: file.space_id ? spaceName(file.space_id) : "Moved Space",
          mark: glyph(Brain),
          open: go((navigation) => navigation.navigate("MemoryEditor", { id: file.id })),
        },
        file.content,
        file.path,
      );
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
        { id: `page:${page}`, kind: "settings", group: "Go to", title: label, mark: glyph(icon), open: go((navigation) => navigation.navigate(page)) },
        "",
        keywords,
      );
    for (const page of Object.keys(settingsPages) as SettingsPageName[]) {
      const { label, icon, keywords } = settingsPages[page];
      add(
        { id: `page:${page}`, kind: "settings", group: "Settings", title: label, mark: glyph(icon), open: go((navigation) => navigation.navigate(page)) },
        "",
        keywords,
      );
    }
    return hits;
  }, [bots, chats, computers, conversations, filePlaces, files, installed, memoryFiles, open, people, projects, spaceId, spaces, tasks, uses, words, workspaces]);
}
