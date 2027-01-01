import type { ServerRequest } from "@misty/live/conversation/conversationsApi";

export type ServerHealthPart = "database" | "storage" | "tunnel" | "calls" | "email";

export interface ServerStatus {
  version: string;
  started_at: string;
  health: { id: ServerHealthPart; ok: boolean; detail: string }[];
  backups: { last_at: string; ok: boolean; detail: string };
  update: { latest: string; available: boolean; checked_at: string };
}

export const healthNames: Record<ServerHealthPart, string> = {
  database: "Database",
  storage: "File storage",
  tunnel: "Connection to the internet",
  calls: "Calls",
  email: "Email",
};

/** What a server says about itself to anyone, before they sign in. */
export interface ServerCapabilities {
  /** Whether Google sign-in is set up. A server that doesn't say is from before it was optional, and has it. */
  google_sign_in?: boolean;
  /** Whether somebody owns the server yet. */
  has_owner?: boolean;
}

/** The account the one-time owner code makes, on a server nobody owns yet. */
export interface OwnerCodeAccount {
  code: string;
  username: string;
  email: string;
  password: string;
}

/** How the owner's server is doing. Only its owner can read it. */
export const readServerStatus = (request: ServerRequest) => request<ServerStatus>("/server/status");

/** Makes a signed-in account the owner of a server that has none, with the code the server printed once. */
export const claimServer = (request: ServerRequest, code: string) =>
  request<void>("/me/owner-code", { method: "POST", body: JSON.stringify({ code }) });
