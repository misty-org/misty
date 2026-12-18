import { apiRequest, apiResponse } from "@/api/client/request";

export interface DeviceSignInRequest {
  name: string;
  created_at: string;
  expires_at: string;
}

export interface DeviceSignInStart {
  id: string;
  user_code: string;
  verification_url: string;
  expires_in: number;
}

export type DeviceSignInWaitResult =
  | { status: "approved"; session_id: string; expires_in?: number }
  | { status: "refused" }
  | { status: "expired" };

function parseSseBlock(block: string): DeviceSignInWaitResult | null {
  let eventName = "";
  const dataLines: string[] = [];
  for (const line of block.split("\n")) {
    if (!line || line.startsWith(":")) continue;
    if (line.startsWith("event:")) {
      eventName = line.slice(6).trim();
    } else if (line.startsWith("data:")) {
      dataLines.push(line.slice(5).trim());
    }
  }
  if (eventName === "refused") return { status: "refused" };
  if (eventName === "expired") return { status: "expired" };
  if (eventName === "approved") {
    let sessionId = "";
    let expiresIn: number | undefined;
    try {
      const parsed = JSON.parse(dataLines.join("\n") || "{}") as {
        session_id?: unknown;
        expires_in?: unknown;
      };
      if (typeof parsed.session_id === "string") sessionId = parsed.session_id;
      if (typeof parsed.expires_in === "number") expiresIn = parsed.expires_in;
    } catch {}
    return { status: "approved", session_id: sessionId, expires_in: expiresIn };
  }
  return null;
}

export const deviceSignInAPI = {
  start: (input: { name: string; client?: "mobile" | "cli" }) =>
    apiRequest<DeviceSignInStart>("/auth/device", {
      method: "POST",
      body: JSON.stringify(input),
    }),
  wait: async (id: string, signal?: AbortSignal): Promise<DeviceSignInWaitResult> => {
    const response = await apiResponse(`/auth/device/${encodeURIComponent(id)}`, {
      headers: { Accept: "text/event-stream" },
      signal,
    });
    if (!response.body) {
      return { status: "expired" };
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    try {
      while (!signal?.aborted) {
        const chunk = await reader.read();
        if (chunk.done) break;
        buffer += decoder.decode(chunk.value, { stream: true }).replace(/\r\n/g, "\n");
        let end: number;
        while ((end = buffer.indexOf("\n\n")) >= 0) {
          const block = buffer.slice(0, end);
          buffer = buffer.slice(end + 2);
          const result = parseSseBlock(block);
          if (result) return result;
        }
      }
      if (buffer.trim()) {
        const trailing = parseSseBlock(buffer);
        if (trailing) return trailing;
      }
      return { status: "expired" };
    } finally {
      await reader.cancel().catch(() => {});
      reader.releaseLock();
    }
  },
  lookup: (code: string, signal?: AbortSignal) =>
    apiRequest<DeviceSignInRequest>(`/auth/device/lookup?code=${encodeURIComponent(code)}`, {
      signal,
    }),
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
