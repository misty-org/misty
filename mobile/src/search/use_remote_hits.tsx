import { nameOf } from "@misty/work/files/workspace_files";
import { askApp } from "@misty/work/host/app_requests";
import { plainLine } from "@misty/work/progress/step_view";
import { chatLink } from "@misty/work/spaces/space_links";
import { taskLink } from "@misty/work/tasks/task_copy";
import { excerpt, fieldScore } from "@misty/work/search/search_rank";
import { useSearchSources, type SearchSource } from "@misty/work/search/search_sources";
import { createSpaceSearch, type SpaceTextHit } from "@misty/work/search/space_search";
import { Folder } from "lucide-react-native";
import { useMemo } from "react";
import { chatName, isDirect, useChats } from "@/model/chat_store";
import { defaultChatId } from "@/model/chat_types";
import { server } from "@/model/server";
import { useStore } from "@/model/store";
import { AuthorFace, TaskMark, fileMark, glyph, type PhoneHit, type PhoneSearchKind } from "./hits";

const searchSpace = createSpaceSearch((path) => server(path));

/** The workspaces on awake computers, the ones worked in last first. */
function useAwakeWorkspaces(most: number) {
  const { workspaces, computers, conversations } = useStore();
  return useMemo(() => {
    const last = new Map<string, string>();
    for (const { workspace_id: id, updated_at: at } of conversations) if (at > (last.get(id) ?? "")) last.set(id, at);
    const awake = new Set(computers.flatMap((item) => (item.online ? [item.id] : [])));
    return workspaces
      .filter((item) => awake.has(item.computerId))
      .sort((a, b) => (last.get(b.id) ?? "").localeCompare(last.get(a.id) ?? ""))
      .slice(0, most);
  }, [computers, conversations, most, workspaces]);
}

/** What has to be asked for: messages and tasks of the server, and files of the computers that hold them. */
export function useRemoteHits(open: boolean, words: string, kind: PhoneSearchKind) {
  const spaces = useChats((state) => state.spaces);
  const written = kind === "all" || kind === "messages" || kind === "space";
  const inFiles = kind === "all" || kind === "files";
  const workspaces = useAwakeWorkspaces(kind === "files" ? 12 : 3);
  const asks = open && words.length > 1 && ((written && spaces.length) || (inFiles && workspaces.length));
  const where = [written ? spaces : [], inFiles ? workspaces : []].map((items) => items.map((item) => item.id).join(","));
  const found = useSearchSources<PhoneHit>(asks ? [kind, ...where, words].join("\n") : "", () => {
    const sources: SearchSource<PhoneHit>[] = [];
    if (written)
      for (const space of spaces)
        sources.push(async (signal) =>
          (await searchSpace(space.id, words, { signal, messages: kind !== "space", tasks: kind !== "messages", limit: kind === "messages" ? 20 : 8 })).map(
            (hit, index) => writtenHit(hit, words, space.name, index),
          ),
        );
    if (inFiles)
      for (const workspace of workspaces)
        sources.push(async () => {
          const asked = askApp(workspace.computerId, "workspace.files.find", { workspace: workspace.id, query: words });
          // Someone searching everything isn't told about each computer that didn't answer.
          const { files } = await (kind === "files" ? asked : asked.catch(() => ({ files: [] })));
          return files.slice(0, kind === "files" ? 40 : 8).map((file, index): PhoneHit => ({
            id: `file:${workspace.id}:${file.path}`,
            kind: "files",
            group: "Files",
            title: nameOf(file.path),
            excerpt: file.path === nameOf(file.path) ? undefined : [{ text: file.path, marked: false }],
            detail: workspace.name,
            match: Math.max(fieldScore(words, nameOf(file.path), file.path), 4 - index * 0.1),
            mark: file.isDir ? glyph(Folder) : fileMark(file.path),
            facts: [{ label: "Workspace", value: workspace.name }, { label: "Path", value: file.path }],
            elsewhere: file.isDir ? undefined : { label: "Open in Editor", go: (navigation) => navigation.navigate("Editor", { workspaceId: workspace.id, path: file.path }) },
            open: () => (navigation) =>
              file.isDir
                ? navigation.navigate("Folder", { workspaceId: workspace.id, path: file.path })
                : navigation.navigate("WorkspaceFile", { workspaceId: workspace.id, path: file.path }),
          }));
        });
    return sources;
  });
  return { ...found, asleep: kind === "files" && !workspaces.length };
}

function writtenHit(hit: SpaceTextHit, words: string, spaceName: string, index: number): PhoneHit {
  // Words such as snake_case are only found with their signs kept.
  const plain = plainLine(hit.text ?? "");
  const said = plain.toLowerCase().includes(words.toLowerCase()) ? plain : hit.text;
  const shared = {
    id: `${hit.kind}:${hit.id}`,
    excerpt: said ? excerpt(said, words) : undefined,
    updatedAt: hit.updatedAt,
    detail: spaceName,
    match: Math.max(fieldScore(words, hit.title, hit.text), 5 - index * 0.2),
  };
  if (hit.kind === "task")
    return {
      ...shared,
      kind: "space",
      group: "Tasks",
      title: hit.title,
      mark: <TaskMark id={hit.id} />,
      link: taskLink({ id: hit.id, space_id: hit.spaceId }),
      open: () => (navigation) => navigation.navigate("Task", { id: hit.id, spaceId: hit.spaceId }),
    };
  const chatId = hit.conversationId ?? defaultChatId(hit.spaceId);
  const { chats, people } = useChats.getState();
  const chat = chats.find((item) => item.id === chatId);
  return {
    ...shared,
    kind: "messages",
    group: "Messages",
    title: !chat || isDirect(chat) ? hit.title : `${hit.title} in #${chatName(chat, people)}`,
    mark: <AuthorFace id={hit.authorId} />,
    message: { spaceId: hit.spaceId, id: hit.id },
    link: chatLink(hit.spaceId, { conversationId: hit.conversationId, threadId: hit.threadId, messageId: hit.id }),
    open: () => (navigation) =>
      hit.threadId
        ? navigation.navigate("Thread", { id: hit.threadId, spaceId: hit.spaceId, messageId: hit.id })
        : navigation.navigate("Chat", { id: chatId, messageId: hit.id }),
  };
}
