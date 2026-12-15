import { assertStableAPISession, readAPISessionGeneration } from "@/api/client";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { spaceRequest } from "@/features/spaces/api/api";

export interface Friend {
  user_id: string;
  username: string;
  avatar_version: number;
}
export interface Friends {
  friends: Friend[];
  incoming: Friend[];
  outgoing: Friend[];
}
export interface Direct {
  id: string;
  kind: "direct" | "group";
  title: string;
  members: Friend[];
  last_preview?: string;
  last_at?: string;
  last_seq: number;
  read_seq: number;
  agents?: { name: string; publication_id: string; join_seq: number }[];
}
export interface ChatPost {
  id: string;
  seq: number;
  sender_user_id: string;
  body: string;
  created_at: string;
  reactions?: { emoji: string; user_id: string }[];
  attachments?: { id: string; name: string; mime: string; size: number }[];
}
export interface ChatPage {
  messages: ChatPost[];
  next_before?: number;
}
export interface DirectSend {
  body: string;
  client_nonce: string;
  attachments?: { artifact_id: string; version: number }[];
}

export const directPath = (id: string) => "/dms/" + encodeURIComponent(id);
async function request<T>(path: string, method = "GET", body?: unknown, signal?: AbortSignal) {
  const generation = readAPISessionGeneration();
  const headers = await readDeviceHeaders();
  assertStableAPISession(generation);
  return spaceRequest<T>(path, {
    method,
    cache: "no-store",
    signal,
    headers,
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

export function directName(dm: Direct, userId: string) {
  return (
    dm.title ||
    dm.members
      .filter((person) => person.user_id !== userId)
      .map((p) => p.username)
      .join(", ") ||
    "Conversation"
  );
}

export function mergeMessages(older: ChatPost[], newer: ChatPost[]) {
  const rows = new Map<number, ChatPost>();
  for (const item of [...older, ...newer]) rows.set(item.seq, item);
  return [...rows.values()].sort((a, b) => a.seq - b.seq);
}

export const socialAPI = {
  friends: (signal?: AbortSignal) => request<Friends>("/friends", "GET", undefined, signal),
  requestFriend: (name: string) =>
    request("/friends", "POST", { username: name.trim().replace(/^@/, "") }),
  respond: (userId: string, accept: boolean) =>
    request("/friends/" + encodeURIComponent(userId), accept ? "PUT" : "DELETE"),
  dms: (signal?: AbortSignal) =>
    request<{ conversations: Direct[] }>("/dms", "GET", undefined, signal),
  create: (ids: string[], title: string, history: boolean) => {
    if (ids.length > 1 && !history)
      throw new Error("Confirm group history before inviting members.");
    return request<Direct>("/dms", "POST", {
      user_ids: ids,
      ...(ids.length > 1 ? { title: title.trim(), share_history: true } : {}),
    });
  },
  add: (id: string, userId: string, history: boolean) => {
    if (!history) throw new Error("Confirm group history before inviting members.");
    return request(directPath(id) + "/members", "POST", { user_id: userId, share_history: true });
  },
  addAgent: (id: string, publication: string, revision: number) =>
    request(directPath(id) + "/agents", "POST", { publication_id: publication, revision }),
  leave: (id: string) => request(directPath(id) + "/members/me", "DELETE"),
  read: (id: string, seq: number) => request(directPath(id) + "/read", "PUT", { seq }),
  messages: (id: string, q = "", before?: number, signal?: AbortSignal) => {
    const search = new URLSearchParams();
    if (q.trim()) search.set("q", q.trim());
    if (before) search.set("before", String(before));
    return request<ChatPage>(
      directPath(id) + "/messages" + (search.size ? "?" + search : ""),
      "GET",
      undefined,
      signal,
    );
  },
  send: (id: string, message: DirectSend) =>
    request<ChatPost>(directPath(id) + "/messages", "POST", message),
  react: (id: string, messageId: string, emoji: string, remove: boolean) =>
    request(
      directPath(id) + "/messages/" + encodeURIComponent(messageId) + "/reactions",
      remove ? "DELETE" : "PUT",
      { emoji },
    ),
  publications: () =>
    request<{ publications: { publication_id: string; name: string; revision: number }[] }>(
      "/personal/publications",
    ),
};
