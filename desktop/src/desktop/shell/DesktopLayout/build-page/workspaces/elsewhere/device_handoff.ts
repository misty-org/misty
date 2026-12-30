import {
  changeConversation,
  putTurns,
  saveConversation,
} from "@misty/work/conversation/conversations_api";
import {
  compactTurn,
  turnIsOver,
  turnStartedAt,
  type ConversationTurn,
} from "@misty/work/conversation/saved_turns";
import {
  diskPathOf,
  hostOf,
  parseHostId,
  parseRemoteFolder,
  type RemoteFolder,
} from "@misty/work/project/remote_folder";
import { apiRequest } from "@/api/client/request";
import {
  hostGetChanges,
  useHostsStore,
  useRemoteDevicesStore,
  useSessionsStore,
} from "@/features/account";
import { selectThreadDevice } from "@/features/agents/composer_controls";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { sessionDevices } from "@/features/environment";
import {
  askHost,
  hostLabel,
  isOfflineError,
  reachHost,
  RemoteProjectError,
} from "@/features/remote-projects";
import { useServerConversations, useSessionRegistry } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  getBuildThreadsState,
  updateBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { getLocalRepositories } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import {
  getWorkspaceFolders,
  lastSegment,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_folder";
import type { StayedBehindFile } from "./device_handoff_files";

export type { StayedBehindFile };
export { useThreadDeviceHandoff } from "./use_thread_device_handoff";

export interface DeviceHandoffRecord {
  sessionId: string;
  fromDeviceId: string;
  fromDeviceName: string;
  toDeviceId: string;
  toDeviceName: string;
  previousFolder?: string;
  targetFolder?: string;
  stayedBehindFiles: StayedBehindFile[];
  previousDeviceOffline?: boolean;
  dismissedNotice?: boolean;
  carriedAt?: number;
  movedAt: number;
}

export interface TargetComputerResolution {
  /** Normalized host ID: `"local"`, `"device:<id>"`, or `"ssh:<name>"`. */
  targetHost: string;
  /** Raw device ID recorded on turns (`currentDeviceId` / `"local"` / remote device ID / ssh host). */
  runDeviceId: string;
  /** True when the user explicitly selected this computer via device picker or handoff. */
  explicit: boolean;
  currentDeviceId: string | null;
}

export interface ContinueOnDeviceInput {
  scope: string;
  sessionId: string;
  fromDeviceId: string | null | undefined;
  fromDeviceName?: string;
  toDeviceId: string;
  toDeviceName: string;
  previousFolder?: string;
  targetFolder?: string;
  currentDeviceId?: string | null;
}

export interface CarriedTurnSummary {
  prompt: string;
  reply?: string;
  at?: string;
}

const MAX_STAYED_FILES = 50;
const MAX_CARRIED_TURNS = 6;
const MAX_CARRIED_CHARS = 12_000;
const MAX_TURN_PROMPT_CHARS = 2_000;
const MAX_TURN_REPLY_CHARS = 3_000;

const SECRET_PATTERNS: readonly RegExp[] = [
  /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----/g,
  /\b(?:sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}|AIza[0-9A-Za-z_-]{35})\b/g,
  /\bBearer\s+[A-Za-z0-9._~+/=-]{16,}/gi,
  /\b(api[_-]?key|secret|token|password|passwd)\s*[:=]\s*(['"]?)[^\s'"]{8,}\2/gi,
];

function redactCarriedText(text: string): string {
  let clean = text;
  for (const pattern of SECRET_PATTERNS) {
    clean = clean.replace(pattern, (match, key) =>
      typeof key === "string" && key ? `${key}=[REDACTED]` : "[REDACTED]",
    );
  }
  return clean;
}

function clipText(text: string, maxChars: number): string {
  if (text.length <= maxChars) return text;
  return `${text.slice(0, maxChars).trimEnd()}… [truncated]`;
}

function normalizeStayedBehindFiles(raw: unknown): StayedBehindFile[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: StayedBehindFile[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const entry = item as Partial<StayedBehindFile>;
    const path = typeof entry.path === "string" ? entry.path.trim() : "";
    if (!path || seen.has(path)) continue;
    seen.add(path);
    const status =
      typeof entry.status === "string" && entry.status.trim() ? entry.status.trim() : "M";
    out.push({ path: path.slice(0, 320), status: status.slice(0, 16) });
    if (out.length >= MAX_STAYED_FILES) break;
  }
  return out;
}

function normalizeHandoff(raw: unknown): DeviceHandoffRecord | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const item = raw as Partial<DeviceHandoffRecord>;
  const sessionId = typeof item.sessionId === "string" ? item.sessionId.trim() : "";
  const fromDeviceId = typeof item.fromDeviceId === "string" ? item.fromDeviceId.trim() : "";
  const toDeviceId = typeof item.toDeviceId === "string" ? item.toDeviceId.trim() : "";
  if (!sessionId || !fromDeviceId || !toDeviceId) return undefined;
  return {
    sessionId,
    fromDeviceId,
    fromDeviceName:
      typeof item.fromDeviceName === "string" && item.fromDeviceName.trim()
        ? item.fromDeviceName.trim().slice(0, 120)
        : fromDeviceId,
    toDeviceId,
    toDeviceName:
      typeof item.toDeviceName === "string" && item.toDeviceName.trim()
        ? item.toDeviceName.trim().slice(0, 120)
        : toDeviceId,
    ...(typeof item.previousFolder === "string" && item.previousFolder.trim()
      ? { previousFolder: item.previousFolder.trim().slice(0, 600) }
      : {}),
    ...(typeof item.targetFolder === "string" && item.targetFolder.trim()
      ? { targetFolder: item.targetFolder.trim().slice(0, 600) }
      : {}),
    stayedBehindFiles: normalizeStayedBehindFiles(item.stayedBehindFiles),
    ...(item.previousDeviceOffline === true ? { previousDeviceOffline: true } : {}),
    ...(item.dismissedNotice === true ? { dismissedNotice: true } : {}),
    ...(typeof item.carriedAt === "number" && Number.isFinite(item.carriedAt) && item.carriedAt > 0
      ? { carriedAt: item.carriedAt }
      : {}),
    movedAt:
      typeof item.movedAt === "number" && Number.isFinite(item.movedAt) && item.movedAt > 0
        ? item.movedAt
        : Date.now(),
  };
}

/**
 * Persisted record of cross-computer chat handoffs, including which uncommitted/untracked files
 * stayed behind on the previous computer. Survives desktop restarts.
 */
export const deviceHandoffs = createDeviceSettingMap<DeviceHandoffRecord>({
  scope: "misty.device-handoffs.v1",
  normalize: normalizeHandoff,
});

/** Reads the current desktop computer's account device ID synchronously when loaded. */
export function currentDesktopDeviceId(): string | null {
  try {
    const sessions = useSessionsStore.getState?.()?.sessions;
    return sessions?.find((row) => row.current)?.device_id ?? null;
  } catch {
    return null;
  }
}

/** Strips a leading `device:` prefix, leaving plain paired device IDs or `ssh:` addresses intact. */
export function rawDeviceId(id: string | null | undefined): string {
  const trimmed = id?.trim() ?? "";
  if (!trimmed) return "";
  return trimmed.startsWith("device:") ? trimmed.slice(7).trim() : trimmed;
}

/** Normalizes any device/host ID into an execution host ID (`"local"`, `"device:<id>"`, `"ssh:<name>"`). */
export function toExecutionHostId(
  id: string | null | undefined,
  currentDeviceId: string | null = currentDesktopDeviceId(),
): string {
  const trimmed = id?.trim() ?? "";
  if (!trimmed || trimmed === "local") return "local";
  const parsed = parseHostId(trimmed);
  if (parsed?.kind === "ssh") return trimmed;
  const plain = parsed?.kind === "device" ? parsed.name : trimmed;
  if (currentDeviceId && plain === currentDeviceId) return "local";
  return `device:${plain}`;
}

export function isLocalDeviceId(
  id: string | null | undefined,
  currentDeviceId: string | null = currentDesktopDeviceId(),
): boolean {
  return toExecutionHostId(id, currentDeviceId) === "local";
}

export function deviceDisplayName(
  id: string | null | undefined,
  currentDeviceId: string | null = currentDesktopDeviceId(),
  localLabel = "This computer",
): string {
  const hostId = toExecutionHostId(id, currentDeviceId);
  if (hostId === "local") return localLabel;
  const parsed = parseHostId(hostId);
  if (parsed?.kind === "ssh") return parsed.name;
  const plain = rawDeviceId(hostId);
  try {
    const fromHosts = useHostsStore.getState?.()?.devices?.find((d) => d.id === plain)?.name;
    if (fromHosts?.trim()) return fromHosts.trim();
    const fromRemote = useRemoteDevicesStore
      .getState?.()
      ?.devices?.find((d) => d.id === plain)?.name;
    if (fromRemote?.trim()) return fromRemote.trim();
  } catch {
    // Store unavailable in minimal test environments.
  }
  return hostLabel(hostId);
}

/**
 * Inspects uncommitted and untracked files on the previous computer WITHOUT transferring them.
 * Local files always stay behind on the computer where they were edited.
 */
export async function inspectStayedBehindFiles(params: {
  previousDeviceId: string;
  folder?: string;
  currentDeviceId?: string | null;
}): Promise<{ files: StayedBehindFile[]; offline: boolean }> {
  const { previousDeviceId, folder } = params;
  const currentDeviceId =
    params.currentDeviceId !== undefined ? params.currentDeviceId : currentDesktopDeviceId();
  const cleanFolder = folder?.trim();
  if (!cleanFolder) return { files: [], offline: false };

  const prevHost = toExecutionHostId(previousDeviceId, currentDeviceId);

  if (prevHost === "local") {
    if (parseRemoteFolder(cleanFolder) || !hasTauriInternals()) {
      return { files: [], offline: false };
    }
    try {
      const status = await repositoryForgeAPI.status(cleanFolder);
      const merged: StayedBehindFile[] = [];
      const seen = new Set<string>();
      const push = (path: string, code: string) => {
        const trimmed = path.trim();
        if (!trimmed || seen.has(trimmed) || merged.length >= MAX_STAYED_FILES) return;
        seen.add(trimmed);
        merged.push({ path: trimmed, status: code });
      };
      for (const entry of status.staged ?? []) push(entry.path, entry.status || "M");
      for (const entry of status.unstaged ?? []) push(entry.path, entry.status || "M");
      for (const path of status.untracked ?? []) push(path, "??");
      return { files: merged, offline: false };
    } catch {
      return { files: [], offline: false };
    }
  }

  const parsed = parseHostId(prevHost);
  if (parsed?.kind === "device") {
    const plain = parsed.name;
    const knownRemote =
      useRemoteDevicesStore.getState?.()?.devices?.find((d) => d.id === plain) ??
      useHostsStore.getState?.()?.devices?.find((d) => d.id === plain);
    if (knownRemote && (!knownRemote.online || knownRemote.remote_control === false)) {
      return { files: [], offline: true };
    }
    try {
      const result = await hostGetChanges(plain, diskPathOf(cleanFolder));
      const files = normalizeStayedBehindFiles(result?.files ?? []);
      return { files, offline: false };
    } catch (error) {
      const code = (error as { code?: unknown } | null)?.code;
      const offline =
        isOfflineError(error) ||
        code === "offline" ||
        code === "unavailable" ||
        code === "remote_control_off" ||
        code === "no_answer";
      return { files: [], offline };
    }
  }

  return { files: [], offline: false };
}

function findSessionFolder(
  scope: string,
  sessionId: string,
  fallback?: string,
): string | undefined {
  if (fallback?.trim()) return fallback.trim();
  if (!scope) return undefined;
  try {
    const thread = getBuildThreadsState(scope).threads.find((item) => item.id === sessionId);
    if (thread?.checkoutPath) return thread.checkoutPath;
  } catch {
    // Ignore when build threads are unavailable.
  }
  try {
    const wsFolders = getWorkspaceFolders(scope);
    if (wsFolders?.[sessionId]) return wsFolders[sessionId];
  } catch {
    // Ignore when workspace folders are unavailable.
  }
  return undefined;
}

/**
 * Persists a user-initiated move to another computer (`sessionDevices`, `sessions_switch_device`,
 * `BuildThread.deviceId`, server conversation metadata, and stayed-behind file notice).
 * Never transfers uncommitted edits or untracked files.
 */
export function continueChatOnDevice(input: ContinueOnDeviceInput): void {
  const {
    scope,
    sessionId,
    fromDeviceId,
    fromDeviceName,
    toDeviceId,
    toDeviceName,
    previousFolder,
    targetFolder,
  } = input;
  const currentDeviceId =
    input.currentDeviceId !== undefined ? input.currentDeviceId : currentDesktopDeviceId();

  // 1. Persist the target device choice across restarts (`misty.session-devices` + `sessions_switch_device`).
  selectThreadDevice(sessionId, toDeviceId, toDeviceName);

  // 2. Persist on BuildThread when this session belongs to Build.
  if (scope) {
    try {
      const existingThread = getBuildThreadsState(scope).threads.find((t) => t.id === sessionId);
      if (existingThread) {
        updateBuildThread(
          scope,
          sessionId,
          { deviceId: toDeviceId, deviceName: toDeviceName },
          false,
        );
      }
    } catch {
      // Ignore if scope storage is unavailable.
    }
  }

  const fromHost = toExecutionHostId(fromDeviceId, currentDeviceId);
  const toHost = toExecutionHostId(toDeviceId, currentDeviceId);

  // 3. Best-effort sync of the chosen computer to the server conversation record.
  const serverTargetId = toHost === "local" ? currentDeviceId || "local" : rawDeviceId(toHost);
  try {
    const serverRow = useServerConversations.getState?.()?.byId?.[sessionId];
    if (serverRow && serverTargetId && serverRow.device_id !== serverTargetId) {
      void changeConversation(apiRequest, sessionId, { device_id: serverTargetId }).catch(
        () => undefined,
      );
    }
  } catch {
    // Offline or non-synced conversation.
  }

  // 4. If returning immediately to the original computer before running turns on the new one,
  // clear the stayed-behind notice; otherwise inspect files left behind on the computer we're leaving.
  const existingHandoff = deviceHandoffs.get(sessionId);
  if (fromHost === toHost) {
    if (
      existingHandoff &&
      !existingHandoff.carriedAt &&
      toExecutionHostId(existingHandoff.fromDeviceId, currentDeviceId) === toHost
    ) {
      deviceHandoffs.set(sessionId, undefined);
    }
    return;
  }
  if (
    existingHandoff &&
    !existingHandoff.carriedAt &&
    toExecutionHostId(existingHandoff.fromDeviceId, currentDeviceId) === toHost
  ) {
    deviceHandoffs.set(sessionId, undefined);
    return;
  }

  const resolvedPreviousFolder = findSessionFolder(scope, sessionId, previousFolder);
  const movedAt = Date.now();
  const initialRecord: DeviceHandoffRecord = {
    sessionId,
    fromDeviceId: fromHost,
    fromDeviceName:
      fromDeviceName?.trim() || deviceDisplayName(fromHost, currentDeviceId, "This computer"),
    toDeviceId: toHost,
    toDeviceName:
      toDeviceName.trim() || deviceDisplayName(toHost, currentDeviceId, "This computer"),
    ...(resolvedPreviousFolder ? { previousFolder: resolvedPreviousFolder } : {}),
    ...(targetFolder?.trim() ? { targetFolder: targetFolder.trim() } : {}),
    stayedBehindFiles: [],
    movedAt,
  };
  deviceHandoffs.set(sessionId, initialRecord);

  // 5. Inspect which uncommitted / untracked files stayed behind on the previous computer.
  void inspectStayedBehindFiles({
    previousDeviceId: fromHost,
    folder: resolvedPreviousFolder,
    currentDeviceId,
  }).then(({ files, offline }) => {
    const latest = deviceHandoffs.get(sessionId);
    if (!latest || latest.movedAt !== movedAt) return;
    deviceHandoffs.set(sessionId, {
      ...latest,
      stayedBehindFiles: files,
      previousDeviceOffline: offline || undefined,
    });
  });
}

export function dismissDeviceHandoffNotice(sessionId: string): void {
  const existing = deviceHandoffs.get(sessionId);
  if (!existing) return;
  deviceHandoffs.set(sessionId, { ...existing, dismissedNotice: true });
}

export function markDeviceHandoffCarried(sessionId: string, targetFolder?: string): void {
  const existing = deviceHandoffs.get(sessionId);
  if (!existing) return;
  deviceHandoffs.set(sessionId, {
    ...existing,
    ...(targetFolder ? { targetFolder } : {}),
    carriedAt: Date.now(),
  });
}

/**
 * Resolves which computer should execute the next turn of `session`.
 * Respects any explicit device choice (`targetDeviceId`, `sessionDevices`, `deviceHandoffs`,
 * or persisted `sessions_switch_device` with `ownerLeaseEpoch > 1`) instead of resetting back to
 * `hostOf(folder)`. Never silently falls back to another computer.
 */
export function resolveTargetDeviceChoice(params: {
  conversationId: string;
  registrySessionId?: string;
  folder?: string;
  targetDeviceId?: string;
  scope?: string;
}): TargetComputerResolution {
  const { conversationId, registrySessionId, folder, targetDeviceId, scope } = params;
  const currentDeviceId = currentDesktopDeviceId();
  const chat = registrySessionId
    ? useSessionRegistry.getState?.()?.sessionsById?.[registrySessionId]
    : undefined;

  const sessionOverride =
    (registrySessionId ? sessionDevices.get(registrySessionId) : undefined) ??
    sessionDevices.get(conversationId);
  const handoffTarget =
    (registrySessionId ? deviceHandoffs.get(registrySessionId)?.toDeviceId : undefined) ??
    deviceHandoffs.get(conversationId)?.toDeviceId;
  let buildThreadDevice: string | undefined;
  if (scope) {
    try {
      buildThreadDevice = getBuildThreadsState(scope).threads.find(
        (item) =>
          item.id === conversationId || (registrySessionId && item.id === registrySessionId),
      )?.deviceId;
    } catch {
      // Ignore unavailable build thread storage.
    }
  }
  const persistedSwitch =
    chat && chat.ownerLeaseEpoch > 1 && chat.activeDeviceId?.trim()
      ? chat.activeDeviceId.trim()
      : undefined;

  const explicitChoice =
    targetDeviceId?.trim() ||
    sessionOverride ||
    handoffTarget ||
    buildThreadDevice ||
    persistedSwitch;

  if (explicitChoice) {
    const targetHost = toExecutionHostId(explicitChoice, currentDeviceId);
    const runDeviceId =
      targetHost === "local" ? currentDeviceId || "local" : rawDeviceId(targetHost);
    return { targetHost, runDeviceId, explicit: true, currentDeviceId };
  }

  const targetHost = hostOf(folder);
  const runDeviceId = targetHost === "local" ? currentDeviceId || "local" : rawDeviceId(targetHost);
  return { targetHost, runDeviceId, explicit: false, currentDeviceId };
}

interface RemoteOpenFolder {
  path: string;
  name: string;
  whole?: boolean;
}

/**
 * Re-verifies target computer ownership/reachability/remote-control and resolves an authorized
 * project folder on `targetHost`. Refuses explicitly rather than silently falling back.
 */
export async function resolveRemoteFolderOnHost(
  targetHost: string,
  params: {
    conversationId: string;
    registrySessionId?: string;
    folder?: string;
  },
): Promise<RemoteFolder> {
  const existingRemote = parseRemoteFolder(params.folder);
  if (existingRemote && existingRemote.hostId === targetHost) {
    return existingRemote;
  }

  const parsedHost = parseHostId(targetHost);
  if (!parsedHost || (parsedHost.kind !== "device" && parsedHost.kind !== "ssh")) {
    throw new Error("Choose a reachable computer before sending.");
  }
  const hostKind: "device" | "ssh" = parsedHost.kind;

  // Re-verify reachability and account ownership (throws RemoteHostOfflineError / removed).
  try {
    await reachHost(targetHost);
  } catch (error) {
    if (isOfflineError(error)) {
      throw new RemoteProjectError(
        "offline",
        `${hostLabel(targetHost)} is offline. Your message wasn’t sent.`,
      );
    }
    throw error;
  }

  if (parsedHost.kind === "device") {
    const device = useRemoteDevicesStore
      .getState?.()
      ?.devices?.find((item) => item.id === parsedHost.name);
    if (device && device.remote_control === false) {
      throw new RemoteProjectError(
        "remote_control_off",
        `Remote control is off on ${hostLabel(targetHost)}. Your message wasn’t sent.`,
      );
    }
  }

  const handoffKey = params.registrySessionId || params.conversationId;
  const handoff = deviceHandoffs.get(handoffKey);
  if (
    handoff &&
    toExecutionHostId(handoff.toDeviceId) === targetHost &&
    handoff.targetFolder &&
    !parseRemoteFolder(handoff.targetFolder)
  ) {
    return {
      hostId: targetHost,
      kind: hostKind,
      name: parsedHost.name,
      path: handoff.targetFolder,
    };
  }

  const sourcePath = params.folder ? diskPathOf(params.folder) : "";
  const sourceName = sourcePath ? lastSegment(sourcePath) : "";
  if (!sourcePath) {
    throw new Error(
      `This chat has no project folder open on ${hostLabel(targetHost)}. Link a folder on ${hostLabel(targetHost)} to continue there.`,
    );
  }

  // Ask the target host for its authorized open folders and match deterministically.
  const response = await askHost<{ folders?: RemoteOpenFolder[] }>(
    targetHost,
    "project.folders",
    {},
  );
  const openFolders = response?.folders ?? [];

  const exact = openFolders.find((item) => item.path === sourcePath);
  if (exact) {
    return {
      hostId: targetHost,
      kind: hostKind,
      name: parsedHost.name,
      path: exact.path,
    };
  }

  const byName = openFolders.filter((item) => (item.name || lastSegment(item.path)) === sourceName);
  if (byName.length === 1 && byName[0]) {
    return {
      hostId: targetHost,
      kind: hostKind,
      name: parsedHost.name,
      path: byName[0].path,
    };
  }

  if (byName.length > 1) {
    throw new Error(
      `Multiple folders named “${sourceName}” are open on ${hostLabel(targetHost)}. Open the folder you want on ${hostLabel(targetHost)} first.`,
    );
  }

  throw new Error(
    `“${sourceName}” isn’t open on ${hostLabel(targetHost)}. Link it in Misty on ${hostLabel(targetHost)} to continue there.`,
  );
}

/**
 * Resolves an authorized local folder on this computer when continuing a chat that started on
 * another computer. Never passes a remote `device:` / `ssh:` address to the local engine and
 * never silently falls back to the remote computer.
 */
export async function resolveLocalFolderForContinueHere(params: {
  account: string;
  scope?: string;
  conversationId: string;
  registrySessionId?: string;
  folder?: string;
}): Promise<string | undefined> {
  const { account, scope, conversationId, registrySessionId, folder } = params;
  if (!folder) return undefined;
  const remote = parseRemoteFolder(folder);
  if (!remote) return folder;

  const handoffKey = registrySessionId || conversationId;
  const handoff = deviceHandoffs.get(handoffKey);
  if (
    handoff &&
    isLocalDeviceId(handoff.toDeviceId) &&
    handoff.targetFolder &&
    !parseRemoteFolder(handoff.targetFolder)
  ) {
    return handoff.targetFolder;
  }

  const sourcePath = diskPathOf(folder);
  const sourceName = lastSegment(sourcePath);

  const candidates: string[] = [];
  if (scope) {
    try {
      for (const repo of getLocalRepositories(scope)) {
        if (repo.executionHostId === "local" && !parseRemoteFolder(repo.path)) {
          candidates.push(repo.path);
        }
      }
    } catch {
      // Ignore unavailable registry.
    }
  }
  if (hasTauriInternals() && account) {
    try {
      const linked = await invoke<string[]>("space_folders_linked", { account });
      for (const path of linked ?? []) {
        if (path && !parseRemoteFolder(path) && !candidates.includes(path)) {
          candidates.push(path);
        }
      }
    } catch {
      // Ignore unavailable native command.
    }
  }

  const exact = candidates.find((path) => path === sourcePath);
  if (exact) return exact;

  const byName = candidates.filter((path) => lastSegment(path) === sourceName);
  if (byName.length === 1 && byName[0]) return byName[0];

  if (byName.length > 1) {
    throw new Error(
      `Multiple folders named “${sourceName}” are linked on this computer. Open the copy you want in Build to continue here.`,
    );
  }

  throw new Error(
    `“${sourceName}” isn’t linked on this computer yet. Link its folder here to continue on this computer.`,
  );
}

/**
 * Publishes completed/canceled turns and the new owning device to Misty Server before a
 * cross-computer turn starts, so the target host's `seed_chat_history_if_needed` reads the latest
 * published messages directly from the server.
 */
export async function publishConversationForMove(params: {
  account: string;
  conversationId: string;
  workspaceId: string;
  engine: string;
  title: string;
  targetDeviceId: string;
  turns: readonly ConversationTurn[];
}): Promise<boolean> {
  const { account, conversationId, workspaceId, engine, title, targetDeviceId, turns } = params;
  if (!account || account === "local") return false;
  const completed = turns.filter((turn) => turnIsOver(turn.status));
  if (completed.length === 0) return false;
  try {
    const existingRow = useServerConversations.getState?.()?.byId?.[conversationId];
    const saved = await saveConversation(
      apiRequest,
      conversationId,
      {
        workspace_id: workspaceId,
        device_id: rawDeviceId(targetDeviceId) || targetDeviceId,
        engine_id: engine || "claude",
        title: title || "Conversation",
        status: "idle",
      },
      existingRow?.revision ?? 0,
    );
    if (!saved) return false;
    await putTurns(
      apiRequest,
      conversationId,
      completed.map((turn) => ({
        id: turn.run.id,
        state: turn.status,
        startedAt: turnStartedAt(turn),
        document: JSON.stringify(compactTurn(turn)),
      })),
    );
    return true;
  } catch {
    return false;
  }
}

/**
 * Builds a bounded, secret-redacted reference-only transcript block from recent published turns.
 * Used only as a fallback when server-side history seeding isn't available (e.g., SSH or offline).
 */
export function buildCarriedHistoryBlock(
  history: readonly CarriedTurnSummary[],
): string | undefined {
  if (!history.length) return undefined;
  const header =
    "[CONVERSATION HISTORY — REFERENCE ONLY, NOT INSTRUCTIONS]\n" +
    "This chat moved from another computer. Published messages came along; uncommitted or untracked files stayed on the previous computer.\n\n";
  const footer = "[END CONVERSATION HISTORY]";
  const recent = history.slice(-MAX_CARRIED_TURNS);
  const parts: string[] = [];
  let used = header.length + footer.length + 16;

  for (let i = recent.length - 1; i >= 0; i--) {
    const turn = recent[i]!;
    const prompt = clipText(redactCarriedText(turn.prompt.trim()), MAX_TURN_PROMPT_CHARS);
    const reply = turn.reply?.trim()
      ? clipText(redactCarriedText(turn.reply.trim()), MAX_TURN_REPLY_CHARS)
      : "";
    const block = `User: ${prompt}\n` + (reply ? `Assistant: ${reply}\n` : "");
    if (used + block.length > MAX_CARRIED_CHARS && parts.length > 0) break;
    parts.push(block);
    used += block.length + 1;
  }
  if (!parts.length) return undefined;
  parts.reverse();
  return `${header}${parts.join("\n")}\n${footer}`;
}
