// Adapted from T3 Code's Sidebar.logic.ts groupSidebarThreadsByProject and
// client-runtime/state/threadListLayout.ts (3230a8a3, MIT © 2026 T3 Tools Inc.).
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { isRunning, isWaiting, type HubThreadRow } from "./hub_live";
import { groupOf } from "./thread_shelves";

const projectFolderPreviewCount = 6;
type Channel = Pick<
  SpaceConversation,
  | "space_id"
  | "id"
  | "title"
  | "kind"
  | "readable"
  | "agent_id"
  | "project_name"
  | "project_id"
  | "project_member"
  | "archived_at"
  | "agent_unavailable"
>;
type Source = { projectId: string; projectName: string; channel: string; agentId: string };
export function indexThreadProjects(spaceId: string, channels: readonly Channel[]) {
  const sources = new Map<string, Source>();
  for (const channel of channels) {
    const projectName = channel.project_name?.trim();
    if (
      !spaceId ||
      channel.space_id !== spaceId ||
      !channel.id ||
      channel.kind !== "agent" ||
      !channel.agent_id ||
      channel.agent_unavailable ||
      channel.archived_at ||
      !channel.readable ||
      channel.project_member === false ||
      !channel.project_id ||
      !projectName
    )
      continue;
    sources.set(channel.id, {
      projectId: channel.project_id,
      projectName,
      channel: channel.title.trim(),
      agentId: channel.agent_id,
    });
  }
  return (thread: HubThreadRow) => {
    const source = sources.get(thread.conversation_id);
    if (
      !source ||
      source.agentId !== thread.agent_id ||
      (thread.space_id && thread.space_id !== spaceId)
    )
      return;
    return source;
  };
}
export type ThreadFolders = { source: ReturnType<typeof indexThreadProjects>; twoLines: boolean };

export function groupThreadsByProject(
  rows: readonly HubThreadRow[],
  folders: ThreadFolders | undefined,
  grouped: boolean,
) {
  const projects = new Map<string, { name: string; rows: HubThreadRow[]; preview: number }>();
  const unfiled: HubThreadRow[] = [];
  for (const thread of rows) {
    const source = folders?.source(thread);
    // Reader-defined groups stay intact even across projects. Unlinked and
    // inaccessible channels remain in Active without an inferred project.
    if (!source || (grouped && groupOf(thread))) {
      unfiled.push(thread);
      continue;
    }
    let folder = projects.get(source.projectId);
    if (!folder) {
      folder = { name: source.projectName, rows: [], preview: projectFolderPreviewCount };
      projects.set(source.projectId, folder);
    }
    folder.rows.push(thread);
    if (isWaiting(thread) || isRunning(thread) || thread.can_approve)
      folder.preview = Math.max(folder.preview, folder.rows.length);
  }
  return { projects, unfiled };
}
