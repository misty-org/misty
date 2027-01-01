import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { itemEvent, readRecordedItem } from "@misty/agent-kit/turns/recordedItems";
import { parseHostId } from "@misty/core/project/remoteFolder";
import { createDeviceSettingMap } from "@shared/lib/deviceSettingMap";

export interface StayedBehindFile {
  path: string;
  status: string;
}

const MAX_STAYED_FILES = 50;
const MAX_DISMISSED_KEYS = 20;

const FILE_MUTATION_TOOLS = new Set([
  "write",
  "edit",
  "multiedit",
  "notebookedit",
  "apply_patch",
  "file_write",
  "file_edit",
  "patch",
  "str_replace",
  "str_replace_editor",
  "create_file",
  "delete_file",
  "replace_file_content",
  "multi_replace_file_content",
  "write_to_file",
]);

function normalizeDismissedKeys(raw: unknown): string[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out: string[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const trimmed = item.trim().slice(0, 240);
    if (!trimmed || seen.has(trimmed)) continue;
    seen.add(trimmed);
    out.push(trimmed);
    if (out.length >= MAX_DISMISSED_KEYS) break;
  }
  return out;
}

/**
 * Persists per-handoff notice dismissals keyed by session ID so dismissing one computer
 * move survives restarts without silencing a future move to another computer.
 */
export const dismissedHandoffNotices = createDeviceSettingMap<string[]>({
  scope: "misty.dismissed-handoffs.v1",
  normalize: normalizeDismissedKeys,
});

export function buildHandoffDismissalKey(
  fromHost: string,
  toHost: string,
  stamp: string | number,
): string {
  return `${fromHost}->${toHost}:${stamp}`.slice(0, 240);
}

export function persistHandoffDismissal(sessionId: string, handoffKey: string): void {
  if (!sessionId || !handoffKey) return;
  dismissedHandoffNotices.set(sessionId, (current = []) => {
    if (current.includes(handoffKey)) return current;
    return [handoffKey, ...current].slice(0, MAX_DISMISSED_KEYS);
  });
}

export function useHandoffDismissed(sessionId: string, handoffKey: string | undefined): boolean {
  const keys = dismissedHandoffNotices.useEntry(sessionId);
  if (!handoffKey || !keys) return false;
  return keys.includes(handoffKey);
}

function fileChangeStatus(kind: string | undefined): string {
  switch (kind) {
    case "add":
      return "A";
    case "delete":
      return "D";
    case "move":
      return "R";
    default:
      return "M";
  }
}

function pushFile(
  out: StayedBehindFile[],
  seen: Set<string>,
  rawPath: unknown,
  rawStatus?: unknown,
): void {
  if (out.length >= MAX_STAYED_FILES || typeof rawPath !== "string") return;
  const path = rawPath.trim();
  if (!path || seen.has(path)) return;
  seen.add(path);
  const status =
    typeof rawStatus === "string" && rawStatus.trim() ? rawStatus.trim().slice(0, 16) : "M";
  out.push({ path: path.slice(0, 320), status });
}

function extractPathsFromList(value: unknown, out: StayedBehindFile[], seen: Set<string>): void {
  if (!Array.isArray(value)) return;
  for (const entry of value) {
    if (typeof entry === "string") {
      pushFile(out, seen, entry, "M");
    } else if (entry && typeof entry === "object") {
      const record = entry as {
        path?: unknown;
        moveTo?: unknown;
        status?: unknown;
        kind?: unknown;
      };
      pushFile(
        out,
        seen,
        record.moveTo || record.path,
        typeof record.status === "string"
          ? record.status
          : typeof record.kind === "string"
            ? fileChangeStatus(record.kind)
            : "M",
      );
    }
  }
}

function normalizeHost(id: string | null | undefined, currentDeviceId: string | null): string {
  const trimmed = id?.trim() ?? "";
  if (!trimmed || trimmed === "local") return "local";
  const parsed = parseHostId(trimmed);
  if (parsed?.kind === "ssh") return trimmed;
  const plain = parsed?.kind === "device" ? parsed.name : trimmed;
  if (currentDeviceId && plain === currentDeviceId) return "local";
  return `device:${plain}`;
}

/**
 * Scans turns from newest to oldest to find the most recent turn that ran on a different
 * computer than `currentTargetHost`.
 */
export function inferPriorDeviceFromRuns(
  runs: readonly ConversationTurn[],
  currentTargetHost: string,
  currentDeviceId: string | null,
): { hostId: string; lastRunId: string } | null {
  for (let i = runs.length - 1; i >= 0; i--) {
    const turn = runs[i]!;
    const rawDev = turn.run.device_id?.trim();
    if (!rawDev) continue;
    const turnHost = normalizeHost(rawDev, currentDeviceId);
    if (turnHost !== currentTargetHost) {
      return { hostId: turnHost, lastRunId: turn.run.id };
    }
  }
  return null;
}

/**
 * Reads git/turn snapshot metadata and recorded `file_change` / file-mutation tool events from
 * turns that ran on `previousDeviceHost`, so stayed-behind files are surfaced even when the
 * prior computer is offline and live git status cannot be queried.
 */
export function extractPriorDeviceFiles(
  runs: readonly ConversationTurn[],
  previousDeviceHost: string | null | undefined,
  currentDeviceId: string | null,
  movedAt?: number,
): StayedBehindFile[] {
  if (!runs.length || !previousDeviceHost) return [];
  const targetPrevHost = normalizeHost(previousDeviceHost, currentDeviceId);
  const out: StayedBehindFile[] = [];
  const seen = new Set<string>();

  const hasExplicitDeviceIds = runs.some((turn) => Boolean(turn.run.device_id?.trim()));

  for (let i = runs.length - 1; i >= 0; i--) {
    const turn = runs[i]!;
    const rawDev = turn.run.device_id?.trim();
    if (hasExplicitDeviceIds) {
      if (!rawDev || normalizeHost(rawDev, currentDeviceId) !== targetPrevHost) continue;
    } else if (movedAt) {
      const startedMs = Date.parse(turn.run.created_at ?? "") || 0;
      if (startedMs > movedAt) continue;
    }

    for (let j = turn.events.length - 1; j >= 0; j--) {
      const event = turn.events[j]!;
      const payload = event.payload ?? {};

      // 1. Explicit git/turn snapshot metadata if recorded on the turn.
      extractPathsFromList(payload.uncommitted_files, out, seen);
      extractPathsFromList(payload.changed_files, out, seen);
      extractPathsFromList(payload.stayed_behind_files, out, seen);
      const snapshot = payload.snapshot as { files?: unknown; changed_files?: unknown } | undefined;
      if (snapshot && typeof snapshot === "object") {
        extractPathsFromList(snapshot.files, out, seen);
        extractPathsFromList(snapshot.changed_files, out, seen);
      }

      // 2. Recorded structured `file_change` turn items.
      if (event.kind === itemEvent) {
        const item = readRecordedItem(payload);
        if (item?.type === "file_change") {
          if (item.changes.length > 0) {
            for (const change of item.changes) {
              pushFile(out, seen, change.moveTo || change.path, fileChangeStatus(change.kind));
            }
          } else if (item.path) {
            pushFile(out, seen, item.path, "M");
          }
        }
        continue;
      }

      // 3. Fallback `tool_call` events for file writes/edits.
      if (event.kind === "tool_call") {
        const toolName = typeof payload.tool === "string" ? payload.tool.trim().toLowerCase() : "";
        if (!FILE_MUTATION_TOOLS.has(toolName)) continue;
        const args = payload.arguments as Record<string, unknown> | null | undefined;
        if (!args || typeof args !== "object") continue;
        pushFile(
          out,
          seen,
          args.file_path ?? args.path ?? args.target_file ?? args.TargetFile,
          "M",
        );
        extractPathsFromList(args.paths, out, seen);
      }
    }
  }

  return out;
}

/** Merges live git uncommitted files with turn-snapshot file lists without duplicates. */
export function mergeStayedBehindFiles(
  liveFiles: readonly StayedBehindFile[],
  snapshotFiles: readonly StayedBehindFile[],
): StayedBehindFile[] {
  if (liveFiles.length === 0) return [...snapshotFiles].slice(0, MAX_STAYED_FILES);
  if (snapshotFiles.length === 0) return [...liveFiles].slice(0, MAX_STAYED_FILES);
  const out: StayedBehindFile[] = [];
  const seen = new Set<string>();
  for (const file of liveFiles) pushFile(out, seen, file.path, file.status);
  for (const file of snapshotFiles) pushFile(out, seen, file.path, file.status);
  return out;
}

export interface OnlineDeviceCandidate {
  id: string;
  online?: boolean;
  host_online?: boolean;
  remote_control?: boolean;
  revoked_at?: string | null;
}

/** Determines whether a normalized host (`local`, `device:<id>`, `ssh:<name>`) is currently online. */
export function isDeviceHostOnline(
  hostId: string | null | undefined,
  currentDeviceId: string | null,
  hostDevices: readonly OnlineDeviceCandidate[],
  remoteDevices: readonly OnlineDeviceCandidate[],
): boolean {
  if (!hostId) return false;
  const normalized = normalizeHost(hostId, currentDeviceId);
  if (normalized === "local") return true;
  const parsed = parseHostId(normalized);
  if (!parsed || parsed.kind !== "device") return false;
  const plain = parsed.name;
  const candidate =
    remoteDevices.find((d) => d.id === plain) ?? hostDevices.find((d) => d.id === plain);
  if (!candidate || candidate.revoked_at) return false;
  const online = Boolean(candidate.host_online ?? candidate.online);
  return online && candidate.remote_control !== false;
}
