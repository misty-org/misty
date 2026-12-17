// Orca 298e0587 artifact-list-view, artifact-link-actions and artifact-display-labels.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { readAPIAccountId } from "@/api/client/session";
import { assertStableAPISession } from "@/api/client";
import { libraryShareLink } from "@/shared/lib/library_share_route";
import type { NamedGrant } from "./personal_library";

const week = 7 * 24 * 60 * 60 * 1000;

export function expiryTime(grant: NamedGrant): number {
  if (grant.expires_at == null) return Infinity;
  if (typeof grant.expires_at !== "string" || !grant.expires_at.endsWith("Z")) return NaN;
  return Date.parse(grant.expires_at);
}

export function expiringSoon(grant: NamedGrant, now = Date.now()): boolean {
  const end = expiryTime(grant);
  return end > now && end <= now + week;
}

export function grantCurrent(grant: NamedGrant, owner: boolean, now = Date.now()) {
  const me = readAPIAccountId();
  return (
    !!me &&
    (owner ? grant.owner_id : grant.recipient_id) === me &&
    !!libraryShareLink(grant.id) &&
    expiryTime(grant) > now
  );
}

export function assertGrant(
  grant: NamedGrant,
  generation: number,
  signal: AbortSignal,
  owner: boolean,
) {
  assertStableAPISession(generation);
  if (signal.aborted || !grantCurrent(grant, owner)) throw Error("Access changed.");
}

export async function copyArtifactLink(
  grant: NamedGrant,
  generation: number,
  signal: AbortSignal,
  owner: boolean,
) {
  assertGrant(grant, generation, signal, owner);
  const link = libraryShareLink(grant.id);
  if (!link) throw Error("Invalid file link.");
  await navigator.clipboard.writeText(link);
  assertStableAPISession(generation);
}
