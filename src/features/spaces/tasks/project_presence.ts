import { useEffect } from "react";
import { create } from "zustand";
import { invoke } from "@/native/invoke";
import type { SpaceEvent } from "@/features/spaces/api/dto/core";
import { spaceTaskEvent } from "@/features/spaces/list/apply_realtime_event";

export interface PresenceLine {
  user_id: string;
  branch: string;
  files: string[];
  agent_id: string;
  agent_name: string;
  state: "working" | "waiting";
  updated_at: string;
}

const none: PresenceLine[] = [];

const usePresence = create<{ byProject: Record<string, PresenceLine[]> }>(() => ({ byProject: {} }));

const loading = new Map<string, boolean>();

function refresh(projectId: string) {
  if (loading.has(projectId)) {
    loading.set(projectId, true);
    return;
  }
  loading.set(projectId, false);
  void invoke<PresenceLine[]>("project_live_presence", { projectId })
    .then((lines) => usePresence.setState((state) => ({ byProject: { ...state.byProject, [projectId]: lines } })))
    .catch(() => undefined)
    .finally(() => {
      const again = loading.get(projectId);
      loading.delete(projectId);
      if (again) refresh(projectId);
    });
}

const changes = new Set(["project.presence", "project.keys"]);

export function useProjectPresence(projectId: string): PresenceLine[] {
  useEffect(() => {
    refresh(projectId);
    const listen = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event && changes.has(event.type) && event.entity_id === projectId) refresh(projectId);
    };
    window.addEventListener(spaceTaskEvent, listen);
    return () => window.removeEventListener(spaceTaskEvent, listen);
  }, [projectId]);
  return usePresence((state) => state.byProject[projectId] ?? none);
}

export function presenceFiles(files: string[]) {
  const names = files.map((file) => file.split("/").pop() ?? file);
  if (names.length <= 3) return names.join(", ").replace(/, ([^,]*)$/, " and $1");
  return `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
}
