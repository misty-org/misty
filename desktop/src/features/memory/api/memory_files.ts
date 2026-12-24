import {
  createMemoryFilesApi,
  type ListMemoryFilesParams,
  type MemoryFilesApi,
  type MoveMemoryFileInput,
  type SearchMemoryFilesParams,
  type WriteMemoryFileInput,
} from "@misty/work/memory/memory_files_api";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { apiRequest } from "@/api/client/request";

export type {
  ListMemoryFilesParams,
  MemoryFilesApi,
  MoveMemoryFileInput,
  SearchMemoryFilesParams,
  WriteMemoryFileInput,
};

async function memoryFileRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  const deviceHeaders = await readDeviceHeaders();
  for (const [key, value] of Object.entries(deviceHeaders)) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

export const memoryFilesAPI: MemoryFilesApi = createMemoryFilesApi(memoryFileRequest);
