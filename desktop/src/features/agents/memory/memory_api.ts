import {
  createMemoryFilesApi,
  type ListMemoryFilesParams,
  type MemoryFilesApi,
  type MoveMemoryFileInput,
  type SearchMemoryFilesParams,
  type WriteMemoryFileInput,
} from "@misty/work/memory/memory_files_api";
import type {
  MemoryFileRecord,
  MemoryFileVersionRecord,
  MemoryOrigin,
  MemorySearchHit,
  MemoryTreeNode,
  MemoryWriterKind,
} from "@misty/work/memory/memory_file_types";
import {
  buildMemoryTree,
  findNodePathByFileId,
  needsOriginCheck,
  type MemorySpaceSummary,
} from "@misty/work/memory/memory_tree";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { apiRequest } from "@/api/client/request";

export type {
  ListMemoryFilesParams,
  MemoryFileRecord,
  MemoryFilesApi,
  MemoryFileVersionRecord,
  MemoryOrigin,
  MemorySearchHit,
  MemorySpaceSummary,
  MemoryTreeNode,
  MemoryWriterKind,
  MoveMemoryFileInput,
  SearchMemoryFilesParams,
  WriteMemoryFileInput,
};

export { buildMemoryTree, findNodePathByFileId, needsOriginCheck };

async function memoryRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  const deviceHeaders = await readDeviceHeaders();
  for (const [key, value] of Object.entries(deviceHeaders)) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

export const memoryFilesAPI: MemoryFilesApi = createMemoryFilesApi(memoryRequest);
export const memoryAPI: MemoryFilesApi = memoryFilesAPI;
