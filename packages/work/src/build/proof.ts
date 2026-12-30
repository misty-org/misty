import { askBuild } from "./build_requests";

export type CheckKind = "test" | "typecheck" | "lint" | "build" | "other";
export type ProofState = "running" | "passed" | "failed" | "timed_out" | "stopped";

/** A command that really ran, and what the folder held when it did. */
export type ProofCheck = {
  id: string;
  kind: CheckKind;
  label: string;
  /** The command as it ran, for reading. */
  command: string;
  state: ProofState;
  exit_code: number | null;
  seconds: number;
  /** The newest commit then, and whether there were changes on top of it. */
  commit: string;
  changed_files: boolean;
  /** The code changed since, so it says nothing about the code as it is now. */
  stale: boolean;
  /** It ran on the chat's own computer. */
  on_machine: boolean;
  started_at: number;
};

export type ProofPicture = {
  id: string;
  label: string;
  kind: "image" | "video";
  type: string;
  bytes: number;
  added_at: number;
  stale: boolean;
};

export type ProofItem = {
  id: string;
  label: string;
  done: boolean;
  /** The checks that show it. */
  proof_ids: string[];
  /** Marked as done, but none of its checks passed on the code as it is now. */
  stale: boolean;
  /** Why it wasn't done. */
  skipped: string;
  /** A person looked at it. No agent can set this. */
  reviewed: boolean;
  reviewed_at: number | null;
};

export type ChatProof = {
  checks: ProofCheck[];
  pictures: ProofPicture[];
  items: ProofItem[];
};

type InChat = { conversation: string };
const ask = <T>(name: string, fields: Record<string, unknown>, host?: string | null) =>
  askBuild<T>("proof", { ask: name, ...fields }, host);

export const chatProof = (chat: InChat, host?: string | null) => ask<ChatProof>("read", chat, host);
export const proofOutput = (chat: InChat & { check_id: string }, host?: string | null) =>
  ask<{ text: string; cut: boolean }>("output", chat, host);
/** A part of a picture or recording, as base64. `next` is null at the end. */
export const proofPicture = (
  chat: InChat & { picture_id: string; offset?: number },
  host?: string | null,
) => ask<{ data: string; next: number | null; type: string }>("picture", chat, host);
/** Runs the same command again in the chat's folder. */
export const runProofAgain = (chat: InChat & { check_id: string }, host?: string | null) =>
  ask<ChatProof>("run_again", chat, host);
export const stopProof = (chat: InChat & { check_id: string }, host?: string | null) =>
  ask<ChatProof>("stop", chat, host);
export const removeProof = (chat: InChat & { id: string }, host?: string | null) =>
  ask<ChatProof>("remove", chat, host);
/** Only a person's own click gets here. */
export const reviewProofItem = (
  chat: InChat & { item_id: string; reviewed: boolean },
  host?: string | null,
) => ask<ChatProof>("review", chat, host);

/** The whole picture or recording, put together from its parts. */
export async function wholeProofPicture(
  chat: InChat & { picture_id: string },
  host?: string | null,
): Promise<{ parts: Uint8Array<ArrayBuffer>[]; type: string }> {
  const parts: Uint8Array<ArrayBuffer>[] = [];
  let offset: number | null = 0;
  let type = "";
  while (offset !== null) {
    const part: { data: string; next: number | null; type: string } = await proofPicture(
      { ...chat, offset },
      host,
    );
    const text = atob(part.data);
    const bytes = new Uint8Array(new ArrayBuffer(text.length));
    for (let at = 0; at < text.length; at += 1) bytes[at] = text.charCodeAt(at);
    parts.push(bytes);
    type = part.type;
    offset = part.next;
  }
  return { parts, type };
}
