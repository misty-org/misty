import { readDeviceHeaders } from "@/api/client/device_headers";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";

export interface ChannelMemoryFile {
  id: string;
  space_id: string;
  channel_id: string;
  owner_handle: string;
  name: string;
  path: string;
  content: string;
  updated_by: string;
  updated_by_name: string;
  updated_by_agent: string;
  version: number;
  updated_at: string;
}

export interface PutChannelMemoryBody {
  owner_handle: string;
  name: string;
  content: string;
  agent_name?: string;
  expected_version?: number;
}

const memoryPath = (spaceId: string, channelId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(channelId)}/memory`;

async function call<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const headers = new Headers(await readDeviceHeaders());
  return spacesGateway.get().spaceRequest<T>(path, {
    method,
    headers,
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

export const memoryAPI = {
  list: async (spaceId: string, channelId: string): Promise<ChannelMemoryFile[]> => {
    const res = await call<{ files?: ChannelMemoryFile[] }>(memoryPath(spaceId, channelId));
    return res.files ?? [];
  },
  put: async (
    spaceId: string,
    channelId: string,
    body: PutChannelMemoryBody,
  ): Promise<ChannelMemoryFile> => {
    const res = await call<{ file: ChannelMemoryFile }>(
      memoryPath(spaceId, channelId),
      "PUT",
      body,
    );
    return res.file;
  },
  remove: async (
    spaceId: string,
    channelId: string,
    ownerHandle: string,
    name: string,
  ): Promise<void> => {
    const query = new URLSearchParams({ name });
    if (ownerHandle) query.set("owner", ownerHandle);
    await call<void>(`${memoryPath(spaceId, channelId)}?${query.toString()}`, "DELETE");
  },
};
