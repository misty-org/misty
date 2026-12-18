// T3 Code 3230a8a3 agentSessionScan / agentSessionImport. Explicitly
// selected project only, no transcript is persisted or turned into a prompt.
import {
  engineProvidersAPI,
  type BoundNativeSession,
  type SessionCheckout,
  type DiscoveredNativeSession,
  type ImportedNativeSession,
} from "./engines/providers_api";
import { readDeviceState, updateDeviceState } from "./context-panel/folders/device_state";
import { usePersonalAgentsStore } from "./personal/personal_agents_store";
import { thisComputerDeviceId } from "./personal/use_agents_store";
import { spacesGateway } from "./spaces-gateway/spaces_gateway";
import { privateAgentChannel } from "./channel-threads/private_agent_channel";
import { threadAPI } from "./channel-threads/thread_api";
import { loadChannel } from "./channel-threads/thread_store";
import { agentThreadPath } from "./channel-threads/thread_route";
import { requestOpenRoute } from "@/shared/lib/open_route";
export type { SessionCheckout, ImportedNativeSession, BoundNativeSession };
export type SessionCandidate = DiscoveredNativeSession & {
  provider: string;
  saved: boolean;
  missing?: boolean;
};
export type SessionAgentTarget = {
  id: string;
  channelId: string;
  agentId: string;
  name: string;
};
export type SessionResumeReview = {
  targets: readonly SessionAgentTarget[];
  imported?: BoundNativeSession & { name: string };
};
export interface SessionAccess {
  checkout: SessionCheckout;
  project: string;
  current(): boolean;
}
const opaque = (id: unknown): id is string => typeof id === "string" && /^[0-9a-f]{64}$/.test(id);
const safeKey = (value: unknown): value is string =>
  typeof value === "string" && /^[a-zA-Z0-9_.:-]{1,128}$/.test(value);
const resumableEngine = (engine: unknown): engine is "claude" | "codex" =>
  engine === "claude" || engine === "codex";
function validBound(value: unknown): value is BoundNativeSession {
  if (!value || typeof value !== "object" || Array.isArray(value)) return false;
  const record = value as Record<string, unknown>;
  const keys = Object.keys(record);
  return (
    keys.length === 3 &&
    safeKey(record.threadId) &&
    safeKey(record.channelId) &&
    safeKey(record.agentId)
  );
}
const sources: Readonly<Record<string, string>> = {
  claude: "Claude Code",
  codex: "Codex",
  pi: "Pi",
};
const title = (value: unknown): value is string =>
  typeof value === "string" &&
  value.length <= 160 &&
  Array.from(value).length <= 80 &&
  !/[\p{Cc}\p{Bidi_Control}]/u.test(value);
type Saved = { ids: string[] };
function fail(): never {
  throw Error("Reopen this project and scan again.");
}
function check(access: SessionAccess) {
  if (!access.current()) fail();
}
async function savedScope({ checkout, project }: SessionAccess) {
  const { account, profile, spaceId } = checkout;
  const data = new TextEncoder().encode(
    JSON.stringify([account, profile, spaceId, project, checkout.folder, checkout.remoteKey]),
  );
  const digest = await crypto.subtle.digest("SHA-256", data);
  return (
    "cli-session-refs.v1:" +
    Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("")
  );
}
function ids(record: Saved | null) {
  if (record === null) return [];
  if (
    !record ||
    !Array.isArray(record.ids) ||
    record.ids.length > 5000 ||
    record.ids.some((id) => !opaque(id)) ||
    new Set(record.ids).size !== record.ids.length
  )
    fail();
  return record.ids;
}
export async function scanProjectSessions(access: SessionAccess): Promise<SessionCandidate[]> {
  check(access);
  // Legacy discovery did not accept a scope. Never try that command as a fallback.
  const providers = await engineProvidersAPI.list();
  check(access);
  const allowed = new Set(
    providers
      .filter(
        (p) =>
          p.supportsSessionImport === true &&
          p.scopedSessionImportVersion === 1 &&
          Object.hasOwn(sources, p.id),
      )
      .map((p) => p.id),
  );
  if (!allowed.size) throw new UnsupportedSessionImport();
  const reply = await engineProvidersAPI.discoverSessions(access.checkout, false, access.project);
  check(access);
  if (reply.version !== 1 || !Array.isArray(reply.sessions) || reply.sessions.length > 50) fail();
  const scope = await savedScope(access);
  check(access);
  const saved = new Set(ids(await readDeviceState<Saved>(scope)));
  check(access);
  const seen = new Set<string>();
  const rows = reply.sessions.map((row): SessionCandidate => {
    const keys = row && typeof row === "object" ? Object.keys(row) : [];
    const hasBound = Object.hasOwn(row ?? {}, "bound") && row.bound !== undefined;
    if (
      !row ||
      (hasBound ? keys.length !== 5 || !validBound(row.bound) : keys.length !== 4) ||
      !allowed.has(row.engine) ||
      !opaque(row.id) ||
      seen.has(row.id) ||
      !title(row.title) ||
      !Number.isSafeInteger(row.modifiedMs) ||
      row.modifiedMs < 0 ||
      row.modifiedMs > 8640000000000000
    )
      fail();
    seen.add(row.id);
    return {
      engine: row.engine,
      id: row.id,
      title: row.title,
      modifiedMs: row.modifiedMs,
      ...(hasBound ? { bound: row.bound } : {}),
      provider: sources[row.engine]!,
      saved: saved.has(row.id),
    };
  });
  rows.sort((a, b) => b.modifiedMs - a.modifiedMs || a.id.localeCompare(b.id));
  for (const id of saved)
    if (!seen.has(id))
      rows.push({
        id,
        engine: "",
        title: "Unavailable version " + id.slice(0, 8),
        modifiedMs: 0,
        provider: "",
        saved: true,
        missing: true,
      });
  return rows;
}

export class UnsupportedSessionImport extends Error {}
export async function verifySessionAccess(access: SessionAccess) {
  check(access);
  const reply = await engineProvidersAPI.discoverSessions(access.checkout, true);
  check(access);
  if (reply.version !== 1 || !Array.isArray(reply.sessions) || reply.sessions.length) fail();
}

export async function readProjectSession(access: SessionAccess, picked: SessionCandidate) {
  check(access);
  if (!opaque(picked.id) || picked.missing || !Object.hasOwn(sources, picked.engine)) fail();
  const session = await engineProvidersAPI.importSession(access.checkout, picked.engine, picked.id);
  check(access);
  const keys = session && typeof session === "object" ? Object.keys(session) : [];
  const hasCanResume = Object.hasOwn(session ?? {}, "canResume") && session.canResume !== undefined;
  if (
    session.id !== picked.id ||
    session.engine !== picked.engine ||
    !title(session.title) ||
    (hasCanResume
      ? keys.length !== 5 || typeof session.canResume !== "boolean"
      : keys.length !== 4) ||
    !Array.isArray(session.messages) ||
    session.messages.length > 200
  )
    fail();
  // Keep Pi strictly preview-only even if an unexpected host response sets canResume.
  const canResume = resumableEngine(session.engine) && session.canResume === true;
  let length = 0;
  for (const message of session.messages) {
    if (
      !message ||
      Object.keys(message).length !== 2 ||
      (message.role !== "user" && message.role !== "assistant") ||
      typeof message.text !== "string"
    )
      fail();
    if (message.text.length > 2 * 1024 * 1024) fail();
    length += new TextEncoder().encode(message.text).byteLength;
    if (length > 2 * 1024 * 1024) fail();
  }
  return {
    engine: session.engine,
    id: session.id,
    title: session.title,
    messages: session.messages,
    canResume,
  };
}

function checkPersonalSpace(access: SessionAccess) {
  const { account, spaceId } = access.checkout;
  const state = spacesGateway.get().store.getState();
  const matches = state.spaces.filter((space) => space.id === spaceId);
  if (
    !state.snapshotReady ||
    state.referenceOnly ||
    matches.length !== 1 ||
    !matches[0].is_personal ||
    matches[0].owner_user_id !== account
  )
    fail();
}

function findOwnedAgentName(
  agents: ReturnType<typeof usePersonalAgentsStore.getState>["agents"],
  agentId: string,
  spaceId: string,
  account: string,
): string | undefined {
  const matches = agents.filter(
    (agent) =>
      agent.id === agentId && agent.space_id === spaceId && agent.owner_user_id === account,
  );
  return matches.length === 1 ? matches[0].name?.trim() || undefined : undefined;
}

export async function resolveBoundAgentName(
  access: SessionAccess,
  bound: BoundNativeSession,
): Promise<string> {
  check(access);
  checkPersonalSpace(access);
  if (!validBound(bound)) fail();
  const { account, spaceId } = access.checkout;
  let agentsState = usePersonalAgentsStore.getState();
  let reloaded = false;
  if (agentsState.accountId !== account || !agentsState.agents.length) {
    await agentsState.load(account);
    check(access);
    reloaded = true;
    agentsState = usePersonalAgentsStore.getState();
  }
  let name =
    agentsState.accountId === account && !agentsState.error
      ? findOwnedAgentName(agentsState.agents, bound.agentId, spaceId, account)
      : undefined;
  if (!name && !reloaded) {
    await agentsState.load(account);
    check(access);
    agentsState = usePersonalAgentsStore.getState();
    name =
      agentsState.accountId === account && !agentsState.error
        ? findOwnedAgentName(agentsState.agents, bound.agentId, spaceId, account)
        : undefined;
  }
  if (!name) return "a private agent";
  const listed = await spacesGateway
    .get()
    .conversations(spaceId)
    .catch(() => undefined);
  check(access);
  const verified = listed?.conversations.some(
    (item) =>
      item.id === bound.channelId &&
      item.agent_id === bound.agentId &&
      privateAgentChannel(item, spaceId, account),
  );
  return verified ? name : "a private agent";
}

export async function prepareSessionResume(
  access: SessionAccess,
  picked: SessionCandidate,
): Promise<SessionResumeReview> {
  check(access);
  if (!opaque(picked.id) || picked.missing || !resumableEngine(picked.engine)) fail();
  checkPersonalSpace(access);
  const refreshed = await scanProjectSessions(access);
  check(access);
  const current = refreshed.find((entry) => entry.id === picked.id && !entry.missing);
  if (!current || current.engine !== picked.engine) fail();
  const { account, spaceId } = access.checkout;
  const agentsStore = usePersonalAgentsStore.getState();
  if (agentsStore.accountId !== account || !agentsStore.agents.length) {
    await agentsStore.load(account);
    check(access);
  }
  const latestAgents = usePersonalAgentsStore.getState();
  if (latestAgents.accountId !== account || latestAgents.error) fail();
  if (current.bound) {
    const name = await resolveBoundAgentName(access, current.bound);
    check(access);
    return {
      targets: [],
      imported: {
        ...current.bound,
        name,
      },
    };
  }
  const { conversations } = await spacesGateway.get().conversations(spaceId);
  check(access);
  checkPersonalSpace(access);
  const seen = new Set<string>();
  const targets: SessionAgentTarget[] = [];
  for (const channel of conversations) {
    if (
      !privateAgentChannel(channel, spaceId, account) ||
      channel.id.startsWith("personal_agent_") ||
      (channel.project_id && channel.project_id !== access.project) ||
      seen.has(channel.id)
    )
      continue;
    const agent = latestAgents.agents.find(
      (item) =>
        item.id === channel.agent_id &&
        item.enabled &&
        item.space_id === spaceId &&
        item.owner_user_id === account &&
        item.engine === picked.engine &&
        (!item.project_id || item.project_id === access.project),
    );
    if (!agent) continue;
    seen.add(channel.id);
    targets.push({
      id: channel.id,
      channelId: channel.id,
      agentId: agent.id,
      name: agent.name,
    });
  }
  return { targets };
}

export async function bindProjectSession(
  access: SessionAccess,
  picked: SessionCandidate,
  target: SessionAgentTarget,
): Promise<BoundNativeSession & { created: boolean }> {
  check(access);
  checkPersonalSpace(access);
  if (
    !opaque(picked.id) ||
    picked.missing ||
    !resumableEngine(picked.engine) ||
    !safeKey(target.channelId) ||
    !safeKey(target.agentId)
  )
    fail();
  const deviceId = await thisComputerDeviceId();
  check(access);
  if (!safeKey(deviceId)) fail();
  const reply = await engineProvidersAPI.bindSession(access.checkout, {
    projectId: access.project,
    engine: picked.engine,
    sessionId: picked.id,
    channelId: target.channelId,
    agentId: target.agentId,
    deviceId,
  });
  check(access);
  if (
    !reply ||
    typeof reply !== "object" ||
    Object.keys(reply).length !== 4 ||
    !safeKey(reply.threadId) ||
    !safeKey(reply.channelId) ||
    !safeKey(reply.agentId) ||
    typeof reply.created !== "boolean" ||
    (reply.created && (reply.channelId !== target.channelId || reply.agentId !== target.agentId))
  )
    fail();
  await loadChannel({
    spaceId: access.checkout.spaceId,
    channelId: reply.channelId,
    agentId: reply.agentId,
    projectId: access.project,
  }).catch(() => undefined);
  return reply;
}

export async function openBoundSessionThread(
  access: SessionAccess,
  bound: BoundNativeSession,
  openRoute?: (route: string) => void,
): Promise<void> {
  check(access);
  checkPersonalSpace(access);
  if (!validBound(bound)) fail();
  await verifySessionAccess(access);
  check(access);
  const { account, spaceId } = access.checkout;
  const { conversations } = await spacesGateway.get().conversations(spaceId);
  check(access);
  const channel = conversations.find(
    (item) =>
      item.id === bound.channelId &&
      item.agent_id === bound.agentId &&
      privateAgentChannel(item, spaceId, account),
  );
  if (!channel) fail();
  const { threads } = await threadAPI.list(
    spaceId,
    bound.channelId,
    undefined,
    new AbortController().signal,
  );
  check(access);
  const matches = threads.filter((row) => row.id === bound.threadId);
  if (
    matches.length !== 1 ||
    matches[0].space_id !== spaceId ||
    matches[0].conversation_id !== bound.channelId ||
    matches[0].maker_user_id !== account ||
    matches[0].importing ||
    matches[0].imported ||
    !Array.isArray(matches[0].members) ||
    !matches[0].members.every((id) => id === account)
  )
    fail();
  checkPersonalSpace(access);
  const route = agentThreadPath(spaceId, bound.channelId, bound.threadId);
  if (openRoute) openRoute(route);
  else requestOpenRoute(route, true);
}

export async function changeSavedSession(access: SessionAccess, id: string, add: boolean) {
  if (!opaque(id)) fail();
  await verifySessionAccess(access);
  check(access);
  // Reapply just this id to the latest device revision after a competing window's change.
  const scope = await savedScope(access);
  check(access);
  const next = await updateDeviceState<Saved>(
    scope,
    () => ({ ids: [] }),
    (current) => {
      check(access);
      const before = ids(current);
      if (before.includes(id) === add) return current;
      if (add && before.length >= 5000) fail();
      return { ids: add ? [...before, id] : before.filter((other) => other !== id) };
    },
  );
  check(access);
  return new Set(ids(next));
}
