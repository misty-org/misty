import type { SpaceTeam } from "@misty/work/tasks/task_types";
import type { Chat } from "@/model/chat_types";
import type { LibraryFile } from "@/model/library_types";
import type { Conversation, Workspace } from "@/model/types";
import type { Pages } from "./pages";

/** What this phone knows, to tell which Space something is in. */
export type Known = {
  chats: readonly Pick<Chat, "id" | "spaceId">[];
  teams: readonly Pick<SpaceTeam, "id" | "space_id">[];
  files: readonly Pick<LibraryFile, "id" | "spaceId">[];
  conversations: readonly Pick<Conversation, "id" | "workspace_id">[];
  workspaces: readonly Pick<Workspace, "id" | "spaceId" | "leftSpace">[];
};

/** The Space an open page belongs to. Nothing for the person's own pages, and for what no Space claims, such as a workspace kept from one they left. */
export function spaceOfPage(route: { name: string; params?: object }, known: Known): string | undefined {
  const { id, spaceId, workspaceId, conversationId } = (route.params ?? {}) as { id?: string; spaceId?: string; workspaceId?: string; conversationId?: string };
  const spaceOfWorkspace = (workspace?: Known["workspaces"][number]) => (workspace?.leftSpace ? undefined : workspace?.spaceId);
  const spaceOfConversation = (conversation?: Known["conversations"][number]) => spaceOfWorkspace(known.workspaces.find((item) => item.id === conversation?.workspace_id));
  switch (route.name as keyof Pages) {
    case "Chat":
    case "ChatMembers":
    case "ChatMessages":
      return known.chats.find((item) => item.id === id)?.spaceId;
    case "Space":
    case "SpacePeople":
    case "SpaceRoles":
      return id;
    case "Team":
    case "TeamPeople":
    case "TeamWorkflow":
    case "TeamField":
    case "TeamTemplate":
      return known.teams.find((item) => item.id === id)?.space_id;
    case "File":
    case "FileDetails":
      return known.files.find((item) => item.id === id)?.spaceId;
    case "Conversation":
    case "Overview":
    case "BackgroundTasks":
      return spaceOfConversation(known.conversations.find((item) => item.id === id));
    case "Workspace":
      return spaceOfWorkspace(known.workspaces.find((item) => item.id === id));
    default:
      if (conversationId) return spaceOfConversation(known.conversations.find((item) => item.id === conversationId));
      return spaceId ?? spaceOfWorkspace(known.workspaces.find((item) => item.id === workspaceId));
  }
}
