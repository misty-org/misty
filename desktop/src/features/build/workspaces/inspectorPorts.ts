import type { ResourceSession, WorkspaceEntry } from "@misty-ui/desktop";
import { readResourceSessions } from "@features/agents";
import { invoke } from "@api/native/invoke";
import { sessionIds, sessionKey } from "./workspaceSessions";

export type InspectorTerminal = {
  id: string;
  label?: string;
  workspace?: { id: string; name: string };
  origins: string[];
};

export function validTerminalOrigin(value: unknown): value is string {
  if (typeof value !== "string") return false;
  const match = /^https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]):([1-9]\d{3,4})$/.exec(value);
  return !!match && match[0] === value && Number(match[1]) >= 1024 && Number(match[1]) <= 65535;
}
export type InspectorInventory = {
  terminals: InspectorTerminal[];
  sessions: ResourceSession[];
  previews: Map<string, Set<string>>;
};
export async function readInspectorInventory(
  scope: string,
  entries: readonly WorkspaceEntry[],
  ports: boolean,
  current: () => boolean,
  only?: string,
): Promise<InspectorInventory> {
  const previews = new Map<string, Set<string>>();
  const empty = { sessions: [], terminals: [], previews };
  if (!scope || !current()) return empty;
  const prefix = "mode-terminal-";
  const sessions = (await readResourceSessions(scope)).filter(
    ({ id }) =>
      id.startsWith(prefix) &&
      id.length > prefix.length &&
      id.length <= 160 &&
      !/\p{Cc}/u.test(id) &&
      (only === undefined || id === only),
  );
  if (!sessions.length || !current()) return empty;
  const origins = new Map(sessions.map((session) => [session.id, new Set<string>()]));
  if (ports) {
    const reports = await invoke<unknown>("project_terminal_ports", {
      modeScope: scope,
      device: false,
      terminalIds: Array.from(origins.keys()),
    });
    if (!current()) return empty;
    // Legacy versions only return flat strings. Do not infer who owns them.
    if (!Array.isArray(reports) || reports.some((item) => typeof item === "string"))
      throw new Error("This host cannot attribute ports to terminals.");
    for (const row of reports) {
      if (
        typeof row?.terminalId !== "string" ||
        !origins.has(row.terminalId) ||
        !validTerminalOrigin(row.origin)
      )
        continue;
      origins.get(row.terminalId)?.add(row.origin);
      if (row.localPreview === true && !row.terminalId.startsWith("mode-terminal-scratch-")) {
        const set = previews.get(row.terminalId) ?? new Set<string>();
        set.add(row.origin);
        previews.set(row.terminalId, set);
      }
    }
  }
  const owners = new Map<string, WorkspaceEntry | null>();
  for (const entry of entries) {
    if (entry.archived) continue;
    for (const id of sessionIds(sessionKey(scope, entry.id))) {
      if (origins.has(id)) owners.set(id, owners.has(id) ? null : entry);
    }
  }
  return {
    previews,
    sessions,
    terminals: sessions.map((session) => {
      const owner = owners.get(session.id);
      return {
        id: session.id,
        label: session.label,
        workspace: owner ? { id: owner.id, name: owner.name } : undefined,
        origins: Array.from(origins.get(session.id) ?? []),
      };
    }),
  };
}
