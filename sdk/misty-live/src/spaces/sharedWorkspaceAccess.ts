import type { ServerRequest } from "../conversation/conversationsApi";
import { wireList, wireOf, wireText } from "@misty/core/wireFields";
import type { SharedAccessScope, SharedWorkspace } from "./sharedWorkspaces";

export type SharedInviteKind = "email" | "username" | "github_handle";

export interface SharedAccessMember {
  user_id: string;
  username: string;
  added_by?: string;
  created_at: string;
  is_owner?: boolean;
}

export interface SharedAccessTeam {
  team_id: string;
  name: string;
  key: string;
  member_count: number;
  added_by?: string;
  created_at: string;
}

export interface SharedWorkspaceInvite {
  id: string;
  space_id: string;
  space_name?: string;
  workspace_id: string;
  workspace_name?: string;
  identifier_kind: SharedInviteKind;
  identifier: string;
  invited_user_id?: string;
  invited_username?: string;
  invited_by_user_id: string;
  inviter_name?: string;
  status: "pending" | "accepted" | "declined" | "canceled" | "expired";
  expires_at: string;
  created_at: string;
  resolved_at?: string;
}

export interface SharedWorkspaceAccess {
  workspace_id: string;
  space_id: string;
  access_scope: SharedAccessScope;
  owner_user_id?: string;
  owner_team_id?: string;
  can_manage: boolean;
  members: SharedAccessMember[];
  teams: SharedAccessTeam[];
  invites: SharedWorkspaceInvite[];
}

export interface SharedInviteTarget {
  identifier: string;
  identifier_kind?: SharedInviteKind;
}

export interface SharedBatchInviteItem {
  identifier: string;
  identifier_kind: string;
  outcome: "added" | "invited" | "already_member" | "already_invited" | "error";
  member?: SharedAccessMember;
  invite?: SharedWorkspaceInvite;
  error?: string;
}

export interface SharedBatchInviteResult {
  access: SharedWorkspaceAccess;
  results: SharedBatchInviteItem[];
}

export type SharedTransferStatus = "pending" | "accepted" | "declined" | "canceled" | "expired";

export interface SharedWorkspaceTransfer {
  id: string;
  space_id: string;
  workspace_id: string;
  workspace_name?: string;
  from_user_id: string;
  from_username?: string;
  to_user_id?: string;
  to_username?: string;
  to_team_id?: string;
  to_team_name?: string;
  message: string;
  status: SharedTransferStatus;
  expires_at: string;
  created_at: string;
  resolved_at?: string;
  can_accept?: boolean;
  can_cancel?: boolean;
}

export interface CreateSharedTransferInput {
  to_user_id?: string;
  to_team_id?: string;
  message?: string;
}

export interface AcceptSharedTransferResult {
  workspace: SharedWorkspace;
  transfer: SharedWorkspaceTransfer;
}

export interface QueuedInviteTarget {
  key: string;
  kind: SharedInviteKind;
  identifier: string;
  display: string;
  /** True when typed with `@handle` and valid as either Misty username or GitHub handle. */
  ambiguous?: boolean;
}

const emailPattern = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
const usernamePattern = /^[a-z0-9_]{3,30}$/;
const githubHandlePattern = /^[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?$/;

const validGithubHandle = (value: string) =>
  githubHandlePattern.test(value) && !value.includes("--");

/** Parses one email, Misty username, or GitHub handle (`@handle` or `github:handle`). */
export function parseInviteIdentifier(
  raw: string,
  options?: { allowGitHub?: boolean },
): { target: QueuedInviteTarget } | { error: string } {
  const allowGitHub = options?.allowGitHub ?? true;
  const trimmed = raw.trim();
  if (!trimmed) {
    return {
      error: allowGitHub
        ? "Enter an email address, username, or GitHub handle."
        : "Enter an email address or username.",
    };
  }
  const lower = trimmed.toLowerCase();

  if (lower.startsWith("github:")) {
    if (!allowGitHub) {
      return { error: "Enter an email address or Misty username." };
    }
    const handle = lower.slice("github:".length).replace(/^@/, "");
    if (!validGithubHandle(handle)) {
      return { error: `“${trimmed}” isn’t a valid GitHub handle.` };
    }
    return {
      target: {
        key: `github_handle:${handle}`,
        kind: "github_handle",
        identifier: handle,
        display: `github:${handle}`,
      },
    };
  }

  if (!trimmed.startsWith("@") && trimmed.includes("@")) {
    if (!emailPattern.test(lower)) {
      return { error: `“${trimmed}” isn’t a valid email address.` };
    }
    return {
      target: {
        key: `email:${lower}`,
        kind: "email",
        identifier: lower,
        display: lower,
      },
    };
  }

  if (trimmed.startsWith("@")) {
    const handle = lower.slice(1);
    if (handle.includes("-")) {
      if (!allowGitHub) {
        return { error: `“${trimmed}” isn’t a valid Misty username.` };
      }
      if (!validGithubHandle(handle)) {
        return { error: `“${trimmed}” isn’t a valid GitHub handle.` };
      }
      return {
        target: {
          key: `github_handle:${handle}`,
          kind: "github_handle",
          identifier: handle,
          display: `@${handle}`,
        },
      };
    }
    if (usernamePattern.test(handle)) {
      return {
        target: {
          key: `username:${handle}`,
          kind: "username",
          identifier: handle,
          display: `@${handle}`,
          ambiguous: allowGitHub && validGithubHandle(handle),
        },
      };
    }
    if (allowGitHub && validGithubHandle(handle)) {
      return {
        target: {
          key: `github_handle:${handle}`,
          kind: "github_handle",
          identifier: handle,
          display: `@${handle}`,
        },
      };
    }
    return {
      error: allowGitHub
        ? `“${trimmed}” isn’t a valid username or GitHub handle.`
        : `“${trimmed}” isn’t a valid username.`,
    };
  }

  if (usernamePattern.test(lower)) {
    return {
      target: {
        key: `username:${lower}`,
        kind: "username",
        identifier: lower,
        display: `@${lower}`,
      },
    };
  }

  return {
    error: allowGitHub
      ? `“${trimmed}” isn’t a valid email, username, or github:handle.`
      : `“${trimmed}” isn’t a valid email address or username.`,
  };
}

/** Splits comma-, semicolon-, or whitespace-separated invite inputs into deduplicated targets. */
export function parseInviteList(
  raw: string,
  options?: { allowGitHub?: boolean },
): { targets: QueuedInviteTarget[]; error: string | null } {
  const parts = raw
    .split(/[\s,;]+/)
    .map((part) => part.trim())
    .filter(Boolean);
  if (!parts.length) return { targets: [], error: null };
  const targets: QueuedInviteTarget[] = [];
  const seen = new Set<string>();
  for (const part of parts) {
    const parsed = parseInviteIdentifier(part, options);
    if ("error" in parsed) return { targets, error: parsed.error };
    if (!seen.has(parsed.target.key)) {
      seen.add(parsed.target.key);
      targets.push(parsed.target);
    }
  }
  return { targets, error: null };
}

export function toSharedInviteTarget(target: QueuedInviteTarget): SharedInviteTarget {
  if (target.ambiguous) {
    return { identifier: `@${target.identifier}` };
  }
  return { identifier: target.identifier, identifier_kind: target.kind };
}

export function inviteKindLabel(kind: SharedInviteKind): string {
  if (kind === "email") return "Email";
  if (kind === "github_handle") return "GitHub";
  return "Username";
}

export function inviteTargetDisplay(
  invite: Pick<SharedWorkspaceInvite, "identifier_kind" | "identifier" | "invited_username">,
): string {
  if (invite.invited_username) return `@${invite.invited_username}`;
  if (invite.identifier_kind === "email") return invite.identifier;
  if (invite.identifier_kind === "github_handle") return `github:${invite.identifier}`;
  return `@${invite.identifier}`;
}

export function memberCountLabel(count: number): string {
  return count === 1 ? "1 member" : `${count} members`;
}

export function transferExpiryLabel(expiresAt: string, now: number): string {
  const ms = Date.parse(expiresAt) - now;
  if (Number.isNaN(ms) || ms <= 0) return "Expired";
  const days = Math.ceil(ms / 86_400_000);
  if (days <= 1) return "Expires today";
  if (days === 2) return "Expires tomorrow";
  return `Expires in ${days} days`;
}

const accessOf = (value: unknown): SharedWorkspaceAccess => {
  const raw = wireOf(value);
  return {
    workspace_id: wireText(raw.workspace_id),
    space_id: wireText(raw.space_id),
    access_scope: raw.access_scope === "restricted" ? "restricted" : "space",
    owner_user_id: wireText(raw.owner_user_id) || undefined,
    owner_team_id: wireText(raw.owner_team_id) || undefined,
    can_manage: raw.can_manage === true,
    members: wireList<SharedAccessMember>(raw.members),
    teams: wireList<SharedAccessTeam>(raw.teams),
    invites: wireList<SharedWorkspaceInvite>(raw.invites),
  };
};

const transferOf = (value: unknown): SharedWorkspaceTransfer => {
  const raw = wireOf(value);
  return {
    ...(raw as unknown as SharedWorkspaceTransfer),
    message: wireText(raw.message),
    to_user_id: wireText(raw.to_user_id) || undefined,
    to_username: wireText(raw.to_username) || undefined,
    to_team_id: wireText(raw.to_team_id) || undefined,
    to_team_name: wireText(raw.to_team_name) || undefined,
    resolved_at: wireText(raw.resolved_at) || undefined,
    can_accept: raw.can_accept === true,
    can_cancel: raw.can_cancel === true,
  };
};

const id = encodeURIComponent;
const send = (method: string, body: unknown = {}) => ({ method, body: JSON.stringify(body) });

export function createSharedWorkspaceAccessApi(request: ServerRequest) {
  const one = (space: string, workspace: string) =>
    `/spaces/${id(space)}/shared-workspaces/${id(workspace)}`;
  const spaceTransfers = (space: string) => `/spaces/${id(space)}/shared-workspace-transfers`;

  return {
    getAccess: async (space: string, workspace: string) =>
      accessOf(await request(`${one(space, workspace)}/access`)),

    setScope: async (
      space: string,
      workspace: string,
      input: { access_scope: SharedAccessScope; team_ids?: readonly string[] },
    ) => accessOf(await request(`${one(space, workspace)}/access/scope`, send("PUT", input))),

    batchInvite: async (
      space: string,
      workspace: string,
      targets: readonly SharedInviteTarget[],
    ): Promise<SharedBatchInviteResult> => {
      const raw = wireOf(
        await request(`${one(space, workspace)}/invites`, send("POST", { targets })),
      );
      return {
        access: accessOf(raw.access),
        results: wireList<SharedBatchInviteItem>(raw.results),
      };
    },

    cancelInvite: async (space: string, workspace: string, inviteId: string) =>
      accessOf(
        await request(`${one(space, workspace)}/invites/${id(inviteId)}`, { method: "DELETE" }),
      ),

    removeMember: async (space: string, workspace: string, memberUserId: string) =>
      accessOf(
        await request(`${one(space, workspace)}/access/members/${id(memberUserId)}`, {
          method: "DELETE",
        }),
      ),

    addTeam: async (space: string, workspace: string, teamId: string) =>
      accessOf(
        await request(`${one(space, workspace)}/access/teams`, send("POST", { team_id: teamId })),
      ),

    removeTeam: async (space: string, workspace: string, teamId: string) =>
      accessOf(
        await request(`${one(space, workspace)}/access/teams/${id(teamId)}`, { method: "DELETE" }),
      ),

    incomingInvites: async () =>
      wireList<SharedWorkspaceInvite>(
        wireOf(await request("/me/shared-workspace-invites")).invites,
      ),

    respondInvite: (inviteId: string, action: "accept" | "decline") =>
      request<SharedWorkspace | void>(
        `/me/shared-workspace-invites/${id(inviteId)}/${action}`,
        send("POST"),
      ),

    listSpaceTransfers: async (space: string) =>
      wireList<unknown>(wireOf(await request(spaceTransfers(space))).transfers).map(transferOf),

    listWorkspaceTransfers: async (space: string, workspace: string) =>
      wireList<unknown>(wireOf(await request(`${one(space, workspace)}/transfers`)).transfers).map(
        transferOf,
      ),

    createTransfer: async (space: string, workspace: string, input: CreateSharedTransferInput) =>
      transferOf(await request(`${one(space, workspace)}/transfers`, send("POST", input))),

    acceptTransfer: async (
      space: string,
      transferId: string,
    ): Promise<AcceptSharedTransferResult> => {
      const raw = wireOf(
        await request(`${spaceTransfers(space)}/${id(transferId)}/accept`, send("POST")),
      );
      return {
        workspace: raw.workspace as SharedWorkspace,
        transfer: transferOf(raw.transfer),
      };
    },

    declineTransfer: async (space: string, transferId: string) =>
      transferOf(await request(`${spaceTransfers(space)}/${id(transferId)}/decline`, send("POST"))),

    cancelTransfer: async (space: string, transferId: string) =>
      transferOf(await request(`${spaceTransfers(space)}/${id(transferId)}/cancel`, send("POST"))),
  };
}

export type SharedWorkspaceAccessApi = ReturnType<typeof createSharedWorkspaceAccessApi>;
