import { createPermissionsApi } from "@misty/work/permissions/permissions_api";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { apiRequest } from "@/api/client/request";

export const permissionsAPI = createPermissionsApi(async <T>(path: string, init?: RequestInit) => {
  const headers = new Headers(init?.headers);
  for (const [key, value] of Object.entries(await readDeviceHeaders())) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
});
