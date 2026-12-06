import { invoke } from "@/native/invoke";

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
};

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
