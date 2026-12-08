import { invoke } from "@/native/invoke";
import { useUserStore } from "@/features/account/core";

export interface ProjectMemoryFile {
  person: string;
  person_name: string;
  slot: string;
  name: string;
  content: string;
  version: number;
  updated_at: string;
  updated_by: string;
}

export interface ProjectMemoryPlace {
  projectId: string;
  agentId?: string;
}

export const projectMemoryAPI = {
  list(place: ProjectMemoryPlace): Promise<ProjectMemoryFile[]> {
    return invoke<ProjectMemoryFile[]>("project_memory_list", {
      projectId: place.projectId,
      agentId: place.agentId || null,
    });
  },
  start(place: ProjectMemoryPlace, personName: string): Promise<boolean> {
    return invoke<boolean>("project_memory_start", {
      projectId: place.projectId,
      agentId: place.agentId || null,
      personName,
    });
  },
  async save(place: ProjectMemoryPlace, file: ProjectMemoryFile, content: string): Promise<ProjectMemoryFile> {
    await invoke("project_memory_save", {
      projectId: place.projectId,
      agentId: place.agentId || null,
      person: file.person,
      slot: file.slot,
      name: file.name,
      content,
      personName: file.person_name,
      baseVersion: file.version,
    });
    return { ...file, content, version: file.version + 1 };
  },
  remove(place: ProjectMemoryPlace, file: ProjectMemoryFile): Promise<void> {
    return invoke("project_memory_delete", {
      projectId: place.projectId,
      agentId: place.agentId || null,
      person: file.person,
      slot: file.slot,
      version: file.version,
    });
  },
};

export function startMemory(place: ProjectMemoryPlace) {
  const name = useUserStore.getState().me?.username?.trim() || "";
  return projectMemoryAPI.start(place, name).catch(() => false);
}

export interface MemoryFolder {
  person: string;
  name: string;
  files: ProjectMemoryFile[];
}

export function foldersOf(files: ProjectMemoryFile[]): MemoryFolder[] {
  const folders = new Map<string, MemoryFolder>();
  for (const file of files) {
    const folder = folders.get(file.person) ?? {
      person: file.person,
      name: file.person_name || "Someone",
      files: [],
    };
    folder.files.push(file);
    folders.set(file.person, folder);
  }
  return [...folders.values()];
}

export function memoryTitle(file: ProjectMemoryFile) {
  if (file.name === "MEMORY.md") return "Index";
  const titled = file.content.match(/^---\n[\s\S]*?^title:\s*"?(.*?)"?\s*$/m)?.[1]?.trim();
  if (titled) return titled;
  const heading = file.content.match(/^#\s+(.+)$/m)?.[1]?.trim();
  return heading || file.name.replace(/\.md$/, "").replace(/-/g, " ");
}

export function memorySaveError(reason: unknown) {
  const text = reason instanceof Error ? reason.message : String(reason);
  return /conflict|409|same moment/i.test(text)
    ? "Someone changed this at the same time. Close it and open it again to see their change."
    : text;
}
