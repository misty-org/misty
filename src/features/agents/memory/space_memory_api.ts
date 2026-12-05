import { apiRequest } from "@/api/client";
import { readDeviceHeaders } from "@/api/client/device_headers";

export interface SpaceMemoryFile {
  person: string;
  person_name: string;
  name: string;
  content: string;
  version: number;
  updated_at: string;
  updated_by: string;
}

export interface SpaceMemoryPlace {
  spaceId: string;
  agentId: string;
  conversationId?: string;
}

function memoryPath(place: SpaceMemoryPlace, name = "", person = "") {
  const base = `/spaces/${encodeURIComponent(place.spaceId)}/agents/${encodeURIComponent(place.agentId)}/memory`;
  const path = name ? `${base}/${encodeURIComponent(name)}` : base;
  const query = new URLSearchParams();
  if (place.conversationId) query.set("conversation", place.conversationId);
  if (person) query.set("person", person);
  const tail = query.toString();
  return tail ? `${path}?${tail}` : path;
}

export const spaceMemoryAPI = {
  async list(place: SpaceMemoryPlace): Promise<SpaceMemoryFile[]> {
    const body = await apiRequest<{ files?: SpaceMemoryFile[] }>(memoryPath(place));
    return body.files ?? [];
  },
  async save(
    place: SpaceMemoryPlace,
    file: Pick<SpaceMemoryFile, "person" | "name" | "version">,
    content: string,
  ): Promise<SpaceMemoryFile> {
    return apiRequest<SpaceMemoryFile>(memoryPath(place, file.name, file.person), {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...(await readDeviceHeaders()) },
      body: JSON.stringify({ content, base_version: file.version }),
    });
  },
};

export interface MemoryFolder {
  person: string;
  name: string;
  files: SpaceMemoryFile[];
}

export function foldersOf(files: SpaceMemoryFile[]): MemoryFolder[] {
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
