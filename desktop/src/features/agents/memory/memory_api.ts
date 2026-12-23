import { createMemoryApi } from "@misty/work/memory/memory_api";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";

export type { OwnerMemoryItem, SpaceMemoryPublication } from "@misty/work/memory/memory_api";

export const memoryAPI = createMemoryApi(async (path, init) =>
  spacesGateway.get().spaceRequest(path, {
    ...init,
    headers: new Headers(await readDeviceHeaders()),
  }),
);
