import { apiRequest } from "@/api/client/request";

export interface DeviceSignInRequest {
  name: string;
  created_at: string;
  expires_at: string;
}

export const deviceSignInAPI = {
  lookup: (code: string) =>
    apiRequest<DeviceSignInRequest>(`/auth/device/lookup?code=${encodeURIComponent(code)}`),
  approve: (code: string) =>
    apiRequest("/auth/device/approve", {
      method: "POST",
      body: JSON.stringify({ user_code: code }),
    }),
  refuse: (code: string) =>
    apiRequest("/auth/device/refuse", {
      method: "POST",
      body: JSON.stringify({ user_code: code }),
    }),
};
