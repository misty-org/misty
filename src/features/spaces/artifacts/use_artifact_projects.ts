import { useMemo } from "react";
import { useSpaceResource } from "@/features/spaces/api/space_resource";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import { useTaskEvents } from "@/features/spaces/tasks/use_tasks";
import type { Artifact } from "./artifact_types";

async function linkedProjects(spaceId: string) {
  const links: Record<string, string[]> = Object.create(null);
  const add = (tasks: { project_id: string; agent_thread_id?: string }[]) => {
    for (const { project_id, agent_thread_id } of tasks) {
      if (!agent_thread_id || !project_id) continue;
      const ids = (links[agent_thread_id] ??= []);
      if (!ids.includes(project_id)) ids.push(project_id);
    }
  };
  add((await tasksAPI.openTasks(spaceId)).tasks);
  let cursor: string | undefined;
  do {
    const page = await tasksAPI.closedTasks(spaceId, "", cursor);
    add(page.tasks);
    cursor = page.next;
  } while (cursor);
  return links;
}

export function useArtifactProjects(spaceId: string, artifacts: Artifact[]) {
  const needed = artifacts.some((item) => item.thread_id);
  const links = useSpaceResource(needed ? `artifact-projects:${spaceId}` : null, () =>
    linkedProjects(spaceId),
  );
  useTaskEvents(spaceId, (event) => {
    if (!needed) return;
    if (
      event.type === "project.removed" ||
      event.type === "task.removed" ||
      (event.payload.task as { agent_thread_id?: string } | undefined)?.agent_thread_id
    )
      void links.reload({ force: true });
  });
  const projects = useMemo(() => {
    const byFile = new Map<string, string[]>();
    for (const file of artifacts) {
      const ids = links.data?.[file.thread_id] ?? [];
      byFile.set(file.id, file.project_id ? [...new Set([...ids, file.project_id])] : ids);
    }
    return byFile;
  }, [artifacts, links.data]);
  return { projects, loading: links.loading, error: links.error, retry: links.reload };
}
