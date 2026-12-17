// T3 Code guestShareAvailability and GuestShareControls (3230a8a3, MIT © 2026 T3 Tools Inc.).
// Only the short-lived dialog session sees the bearer fragment. It is never a query parameter,
// an API cache entry or a property of a rendered component.
import type { GuestLinkOptions, GuestLinkSummary } from "@misty/ui";
import { apiRequest } from "@/api/client/request";
import { currentAPIBase } from "@/api/deployment/server_choice";
import {
  assertDraftOwner,
  currentDraftOwner,
} from "@/features/agents/conversations/ask/draft_records";
import { currentWindowId } from "@/features/app-windows";
import type { SpaceChannelInfo, SpaceInfo } from "@/features/agents/spaces-gateway/spaces_gateway";
import type { AgentThreadRow } from "./thread_types";

type Space = SpaceInfo & { role?: string; permissions?: readonly string[] };
export interface GuestTarget {
  account: string;
  spaceId: string;
  channelId: string;
  threadId: string;
  administrator: boolean;
}
export function guestTarget(
  account: string,
  space: Space | undefined,
  channel: SpaceChannelInfo,
  thread?: AgentThreadRow,
): GuestTarget | undefined {
  if (
    !account ||
    !space?.id ||
    space.is_personal ||
    !channel.id ||
    channel.space_id !== space.id ||
    channel.kind !== "agent" ||
    channel.audience !== "space" ||
    channel.agent_unavailable ||
    !channel.agent_id ||
    channel.archived_at ||
    channel.project_member === false ||
    channel.readable !== true ||
    !channel.permissions?.includes("messages.write") ||
    channel.id.startsWith("personal_agent_") ||
    !thread?.id ||
    thread.id.startsWith("agent_mention_") ||
    thread.space_id !== space.id ||
    thread.conversation_id !== channel.id ||
    thread.imported ||
    thread.importing
  )
    return;
  const administrator =
    space.role === "owner" || space.permissions?.includes("administrator") === true;
  if (!administrator && thread.maker_user_id !== account) return;
  return { account, spaceId: space.id, channelId: channel.id, threadId: thread.id, administrator };
}

interface ServerLink {
  id: string;
  space_id: string;
  conversation_id: string;
  thread_id: string;
  created_by: string;
  created_at: string;
  label: string;
  scope: GuestLinkOptions["scope"];
  expires_at: string;
  revoked_at?: string;
  use_count: number;
  max_uses?: number;
}
export interface GuestLinksState {
  enabled: boolean;
  links: GuestLinkSummary[];
  freshId?: string;
}
class GuestFailure extends Error {}
const denied = "Guest access changed. Reopen this dialog in the original thread.";
const unsupported = "Update the Misty server to use browser guest links.";
const failed =
  "Couldn’t verify guest access for this thread. Check your connection and permissions. Restricted threads can’t be shared.";
const uncertain = "Misty couldn’t confirm the change. Refresh the link list before trying again.";
export function guestFailure(error: unknown, writing: boolean) {
  return error instanceof GuestFailure ? error.message : writing ? uncertain : failed;
}
function requireValid(ok: unknown, message = denied): asserts ok {
  if (!ok) throw new GuestFailure(message);
}
function originOf(base: string) {
  let url: URL;
  try {
    url = new URL(base);
  } catch {
    throw new GuestFailure("Connect to a trusted Misty server to share a link.");
  }
  const loopback = ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname);
  requireValid(
    (url.protocol === "https:" || (url.protocol === "http:" && loopback)) &&
      !url.username &&
      !url.password &&
      !url.search &&
      !url.hash,
    "Connect to a secure Misty server to share a link.",
  );
  return url.origin;
}
function segment(value: string) {
  requireValid(value && value !== "." && value !== ".." && !/[\\/]/.test(value));
  return encodeURIComponent(value);
}
function entry(link: ServerLink, target: GuestTarget): GuestLinkSummary {
  requireValid(
    link?.space_id === target.spaceId &&
      link.conversation_id === target.channelId &&
      link.thread_id === target.threadId &&
      /^guest_[a-zA-Z0-9_-]+$/.test(link.id) &&
      (link.scope === "read" || link.scope === "comment") &&
      typeof link.label === "string" &&
      typeof link.created_by === "string" &&
      link.created_by &&
      Number.isSafeInteger(link.use_count) &&
      link.use_count >= 0 &&
      Number.isFinite(Date.parse(link.expires_at)),
  );
  const expiry = new Date(link.expires_at);
  const expired = expiry.getTime() <= Date.now();
  return {
    id: link.id,
    label: link.label.trim() || "Guest link " + link.id.slice(-6),
    scope: link.scope,
    expiry: (expired ? "Expired " : "Expires ") + expiry.toLocaleString(),
    status: link.revoked_at
      ? "Revoked"
      : expired
        ? "Expired"
        : link.max_uses && link.use_count >= link.max_uses
          ? "Used up"
          : "Active",
    uses: link.use_count,
    canRevoke: target.administrator || link.created_by === target.account,
  };
}
export function createGuestSession(target: GuestTarget) {
  const base = currentAPIBase();
  const owner = currentDraftOwner();
  const windowId = currentWindowId();
  const controller = new AbortController();
  const space = "/spaces/" + segment(target.spaceId);
  const endpoint =
    space +
    "/conversations/" +
    segment(target.channelId) +
    "/agent-threads/" +
    segment(target.threadId) +
    "/guest-links";
  const settings = space + "/guest-links/settings";
  let issued: { id: string; url: string; expires: number } | undefined;
  let state: GuestLinksState | undefined;
  function check() {
    try {
      assertDraftOwner(owner);
    } catch {
      throw new GuestFailure(denied);
    }
    requireValid(
      windowId &&
        currentWindowId() === windowId &&
        currentAPIBase() === base &&
        owner.account === target.account &&
        owner.spaceId === target.spaceId &&
        !controller.signal.aborted,
    );
    return originOf(base);
  }
  async function call<T>(path: string, method = "GET", body?: unknown) {
    check();
    const response = await apiRequest<T>(path, {
      method,
      cache: "no-store",
      redirect: "error",
      signal: controller.signal,
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
    check();
    return response;
  }
  async function load() {
    state = undefined;
    const listing = await call<{ browser_view?: boolean; links: ServerLink[] }>(
      endpoint + "?browser_view=1",
    );
    requireValid(listing?.browser_view === true && Array.isArray(listing.links), unsupported);
    const links = listing.links.map((link) => entry(link, target));
    const config = await call<{ enabled: boolean }>(settings);
    requireValid(typeof config?.enabled === "boolean", unsupported);
    if (
      !config.enabled ||
      !links.some((link) => link.id === issued?.id && link.status === "Active")
    )
      issued = undefined;
    state = { enabled: config.enabled, links, freshId: issued?.id };
    return state;
  }
  async function create(options: GuestLinkOptions) {
    const origin = check();
    requireValid(
      state?.enabled &&
        !issued &&
        ["read", "comment"].includes(options.scope) &&
        [3600, 86400, 604800, 2592000].includes(options.expiresInSeconds) &&
        new TextEncoder().encode(options.label).length <= 120,
    );
    const links = state.links;
    state = undefined;
    const response = await call<{ link: ServerLink; token: string }>(endpoint, "POST", {
      browser_view: true,
      label: options.label.trim(),
      scope: options.scope,
      expires_in_seconds: options.expiresInSeconds,
    });
    const { link, token } = response;
    requireValid(
      link?.created_by === target.account &&
        link.scope === options.scope &&
        typeof token === "string" &&
        /^view_[A-Za-z0-9_-]{43}$/.test(token) &&
        Date.parse(link.expires_at) - Date.parse(link.created_at) <=
          options.expiresInSeconds * 1000 + 1000,
      uncertain,
    );
    const created = entry(link, target);
    requireValid(
      created.status === "Active" && !links.some((row) => row.id === created.id),
      uncertain,
    );
    issued = {
      id: created.id,
      url: origin + "/guest#" + token,
      expires: Date.parse(link.expires_at),
    };
    state = { enabled: true, links: [created, ...links], freshId: created.id };
    return state;
  }
  async function revoke(id: string) {
    const link = state?.links.find((link) => link.id === id);
    requireValid(state && link?.canRevoke && link.status === "Active");
    const before = state;
    state = undefined;
    await call(endpoint + "/" + segment(id), "DELETE");
    if (issued?.id === id) issued = undefined;
    state = {
      ...before,
      links: before.links.map((row) => (row.id === id ? { ...row, status: "Revoked" } : row)),
      freshId: issued?.id,
    };
    return state;
  }
  async function setEnabled(enabled: boolean) {
    requireValid(target.administrator && state && state.enabled !== enabled);
    const before = state;
    // Check browser capability again before a change affecting other threads.
    const current = await load();
    requireValid(
      current.enabled === before.enabled,
      "Guest access changed. Refresh and review the current setting.",
    );
    state = undefined;
    const config = await call<{ enabled: boolean }>(settings, "PUT", { enabled });
    requireValid(config?.enabled === enabled, uncertain);
    issued = undefined;
    return load();
  }
  async function copy() {
    check();
    requireValid(
      state?.enabled && issued && issued.expires > Date.now(),
      "This guest link is no longer available. Refresh the list.",
    );
    try {
      await navigator.clipboard.writeText(issued.url);
    } catch {
      throw new GuestFailure("Couldn’t copy the link. Check clipboard access and try again.");
    }
    check();
  }
  function dispose() {
    controller.abort();
    state = undefined;
    issued = undefined;
  }
  return { load, create, revoke, setEnabled, copy, dispose };
}
