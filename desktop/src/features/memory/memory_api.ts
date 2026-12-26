import { createMemoryApi } from "@misty/work/memory/memory_api";
import { createMemoryFilesApi } from "@misty/work/memory/memory_files_api";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { apiRequest } from "@/api/client/request";

async function memoryRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  for (const [key, value] of Object.entries(await readDeviceHeaders())) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

export const memoryAPI = createMemoryApi(memoryRequest);
/** How-tos are kept as Markdown files. */
export const memoryFilesAPI = createMemoryFilesApi(memoryRequest);
