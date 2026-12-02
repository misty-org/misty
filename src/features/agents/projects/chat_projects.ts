import { useEffect } from "react";
import { create } from "zustand";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { projectNative } from "./project_native";

export interface ChatProject {
  id: string;
  spaceId: string;
  name: string;
  key: string;
  repo: string;
  clone: string | null;
}

interface SpaceProjectRow {
  id: string;
  name: string;
  key?: string;
  github_repo?: string;
  archived_at?: string | null;
}

interface ChatProjectsState {
  bySpace: Record<string, ChatProject[]>;
  load(spaceId: string): Promise<ChatProject[]>;
  cloned(spaceId: string, projectId: string, path: string): void;
}

const reading = new Map<string, Promise<ChatProject[]>>();

async function readProjects(spaceId: string): Promise<ChatProject[]> {
  const gateway = spacesGateway.maybe();
  if (!gateway) return [];
  const { projects } = await gateway.spaceRequest<{ projects: SpaceProjectRow[] }>(
    `/spaces/${encodeURIComponent(spaceId)}/projects`,
  );
  const open = projects.filter((project) => !project.archived_at);
  return Promise.all(
    open.map(async (project) => ({
      id: project.id,
      spaceId,
      name: project.name,
      key: project.key ?? "",
      repo: project.github_repo ?? "",
      clone: await projectNative.cloneOf(spaceId, project.id).catch(() => null),
    })),
  );
}

export const useChatProjects = create<ChatProjectsState>((set, get) => ({
  bySpace: {},
  load(spaceId) {
    const running = reading.get(spaceId);
    if (running) return running;
    const read = readProjects(spaceId)
      .then((projects) => {
        set({ bySpace: { ...get().bySpace, [spaceId]: projects } });
        return projects;
      })
      .finally(() => reading.delete(spaceId));
    reading.set(spaceId, read);
    return read;
  },
  cloned(spaceId, projectId, path) {
    const projects = get().bySpace[spaceId] ?? [];
    set({
      bySpace: {
        ...get().bySpace,
        [spaceId]: projects.map((project) =>
          project.id === projectId ? { ...project, clone: path } : project,
        ),
      },
    });
  },
}));

const none: ChatProject[] = [];

export function useSpaceChatProjects(spaceId: string | undefined): ChatProject[] {
  const projects = useChatProjects((state) => (spaceId ? state.bySpace[spaceId] : undefined));
  useEffect(() => {
    if (spaceId && !useChatProjects.getState().bySpace[spaceId])
      void useChatProjects
        .getState()
        .load(spaceId)
        .catch(() => undefined);
  }, [spaceId]);
  return projects ?? none;
}
