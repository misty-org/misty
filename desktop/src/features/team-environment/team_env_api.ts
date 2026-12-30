import { create } from "zustand";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { apiRequest } from "@/api/client/request";
import { spaceWindow } from "@/features/app-windows";
import { spacePermissionsEvent } from "@/shared/lib/space_permissions_event";
import { errorText } from "@/shared/lib/format";

export type TeamHistoryPage = "plain_policy" | "social" | "tasks" | "library" | "work";
export type TeamMcpTransport = "stdio" | "http" | "sse";

export interface TeamPlainPolicy {
  environment: string;
  ask_first: string[];
  never_allow: string[];
  notes: string;
}

export interface SpaceTeamApprovalPolicy {
  space_id: string;
  revision: number;
  can_edit: boolean;
  plain_policy: TeamPlainPolicy;
  summary: string;
  updated_by: string;
  updated_by_name: string;
  updated_at?: string;
}

export interface SpacePermissionHistoryEntry {
  id: string;
  space_id: string;
  page: TeamHistoryPage;
  revision: number;
  rules: Record<string, unknown>;
  plain_policy?: TeamPlainPolicy | null;
  summary: string;
  updated_by: string;
  updated_by_name: string;
  created_at: string;
}

export interface RestorePermissionHistoryResult {
  page: TeamHistoryPage;
  document?: unknown;
  policy?: SpaceTeamApprovalPolicy | null;
  history_entry: SpacePermissionHistoryEntry;
}

export interface TeamSkillFile {
  path: string;
  content: string;
}

export interface SpaceTeamSkill {
  id: string;
  space_id: string;
  slug: string;
  name: string;
  description: string;
  version: string;
  content_markdown: string;
  files: TeamSkillFile[];
  enabled: boolean;
  updated_by: string;
  updated_by_name: string;
  created_at: string;
  updated_at: string;
}

export interface SpaceTeamSkillInput {
  slug?: string;
  name: string;
  description: string;
  version?: string;
  content_markdown: string;
  files?: TeamSkillFile[];
  enabled?: boolean;
}

export interface SpaceTeamMcpServer {
  id: string;
  space_id: string;
  name: string;
  description: string;
  transport: TeamMcpTransport;
  command: string;
  args: string[];
  url: string;
  env_keys: string[];
  headers_keys: string[];
  disabled_tools: string[];
  enabled: boolean;
  updated_by: string;
  updated_by_name: string;
  created_at: string;
  updated_at: string;
}

export interface SpaceTeamMcpServerInput {
  name: string;
  description: string;
  transport: TeamMcpTransport;
  command?: string;
  args?: string[];
  url?: string;
  env_keys: string[];
  headers_keys: string[];
  disabled_tools?: string[];
  enabled?: boolean;
}

export interface SpaceTeamModelGuide {
  space_id: string;
  revision: number;
  can_edit: boolean;
  content: string;
  updated_by: string;
  updated_by_name: string;
  updated_at?: string;
}

export interface SpaceTeamEnvironment {
  space_id: string;
  can_edit: boolean;
  approval_policy: SpaceTeamApprovalPolicy;
  skills: SpaceTeamSkill[];
  mcp_servers: SpaceTeamMcpServer[];
  model_guide: SpaceTeamModelGuide;
}

async function teamEnvRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  for (const [key, value] of Object.entries(await readDeviceHeaders())) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

const sendJson = (method: string, body?: unknown): RequestInit => ({
  method,
  ...(body !== undefined ? { body: JSON.stringify(body) } : {}),
});

const base = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/team-env`;

export const teamEnvAPI = {
  getEnvironment: (spaceId: string) => teamEnvRequest<SpaceTeamEnvironment>(base(spaceId)),

  getApprovalPolicy: (spaceId: string) =>
    teamEnvRequest<SpaceTeamApprovalPolicy>(`${base(spaceId)}/policy`),

  saveApprovalPolicy: (
    spaceId: string,
    payload: { revision: number; plain_policy: TeamPlainPolicy; summary?: string },
  ) => teamEnvRequest<SpaceTeamApprovalPolicy>(`${base(spaceId)}/policy`, sendJson("PUT", payload)),

  listPermissionHistory: (spaceId: string, options?: { page?: string; limit?: number }) => {
    const query = new URLSearchParams();
    if (options?.page) query.set("page", options.page);
    if (options?.limit) query.set("limit", String(options.limit));
    const suffix = query.toString() ? `?${query.toString()}` : "";
    return teamEnvRequest<{ entries: SpacePermissionHistoryEntry[]; can_edit: boolean }>(
      `${base(spaceId)}/policy/history${suffix}`,
    );
  },

  restorePermissionHistory: (spaceId: string, historyId: string, summary?: string) =>
    teamEnvRequest<RestorePermissionHistoryResult>(
      `${base(spaceId)}/policy/history/${encodeURIComponent(historyId)}/restore`,
      sendJson("POST", summary ? { summary } : {}),
    ),

  listSkills: (spaceId: string) =>
    teamEnvRequest<{ skills: SpaceTeamSkill[]; can_edit: boolean }>(`${base(spaceId)}/skills`),

  createSkill: (spaceId: string, input: SpaceTeamSkillInput) =>
    teamEnvRequest<SpaceTeamSkill>(`${base(spaceId)}/skills`, sendJson("POST", input)),

  updateSkill: (spaceId: string, skillId: string, input: SpaceTeamSkillInput) =>
    teamEnvRequest<SpaceTeamSkill>(
      `${base(spaceId)}/skills/${encodeURIComponent(skillId)}`,
      sendJson("PATCH", input),
    ),

  deleteSkill: (spaceId: string, skillId: string) =>
    teamEnvRequest<void>(`${base(spaceId)}/skills/${encodeURIComponent(skillId)}`, {
      method: "DELETE",
    }),

  listMcpServers: (spaceId: string) =>
    teamEnvRequest<{ mcp_servers: SpaceTeamMcpServer[]; can_edit: boolean }>(
      `${base(spaceId)}/mcp-servers`,
    ),

  createMcpServer: (spaceId: string, input: SpaceTeamMcpServerInput) =>
    teamEnvRequest<SpaceTeamMcpServer>(`${base(spaceId)}/mcp-servers`, sendJson("POST", input)),

  updateMcpServer: (spaceId: string, serverId: string, input: SpaceTeamMcpServerInput) =>
    teamEnvRequest<SpaceTeamMcpServer>(
      `${base(spaceId)}/mcp-servers/${encodeURIComponent(serverId)}`,
      sendJson("PATCH", input),
    ),

  deleteMcpServer: (spaceId: string, serverId: string) =>
    teamEnvRequest<void>(`${base(spaceId)}/mcp-servers/${encodeURIComponent(serverId)}`, {
      method: "DELETE",
    }),

  getModelGuide: (spaceId: string) =>
    teamEnvRequest<SpaceTeamModelGuide>(`${base(spaceId)}/model-guide`),

  saveModelGuide: (spaceId: string, payload: { revision: number; content: string }) =>
    teamEnvRequest<SpaceTeamModelGuide>(`${base(spaceId)}/model-guide`, sendJson("PUT", payload)),
};

export interface SpaceTeamEnvCacheEntry {
  environment: SpaceTeamEnvironment | null;
  historyByPage: Record<string, SpacePermissionHistoryEntry[]>;
  historyCanEdit?: boolean;
  loading: boolean;
  error: string;
  fetchedAt: number;
}

const emptyEntry = (): SpaceTeamEnvCacheEntry => ({
  environment: null,
  historyByPage: {},
  loading: false,
  error: "",
  fetchedAt: 0,
});

interface TeamEnvStoreState {
  activeSpaceId: string;
  bySpace: Record<string, SpaceTeamEnvCacheEntry>;
  setActiveSpaceId: (spaceId: string) => void;
  loadEnvironment: (
    spaceId: string,
    options?: { force?: boolean },
  ) => Promise<SpaceTeamEnvironment | null>;
  loadHistory: (spaceId: string, page?: string) => Promise<SpacePermissionHistoryEntry[]>;
  saveApprovalPolicy: (
    spaceId: string,
    payload: { revision: number; plain_policy: TeamPlainPolicy; summary?: string },
  ) => Promise<SpaceTeamApprovalPolicy>;
  restoreHistory: (
    spaceId: string,
    historyId: string,
    summary?: string,
  ) => Promise<RestorePermissionHistoryResult>;
  createSkill: (spaceId: string, input: SpaceTeamSkillInput) => Promise<SpaceTeamSkill>;
  updateSkill: (
    spaceId: string,
    skillId: string,
    input: SpaceTeamSkillInput,
  ) => Promise<SpaceTeamSkill>;
  deleteSkill: (spaceId: string, skillId: string) => Promise<void>;
  createMcpServer: (spaceId: string, input: SpaceTeamMcpServerInput) => Promise<SpaceTeamMcpServer>;
  updateMcpServer: (
    spaceId: string,
    serverId: string,
    input: SpaceTeamMcpServerInput,
  ) => Promise<SpaceTeamMcpServer>;
  deleteMcpServer: (spaceId: string, serverId: string) => Promise<void>;
  saveModelGuide: (
    spaceId: string,
    payload: { revision: number; content: string },
  ) => Promise<SpaceTeamModelGuide>;
  reset: () => void;
}

const STALE_MS = 15_000;

function patchEntry(
  bySpace: Record<string, SpaceTeamEnvCacheEntry>,
  spaceId: string,
  updater: (current: SpaceTeamEnvCacheEntry) => SpaceTeamEnvCacheEntry,
): Record<string, SpaceTeamEnvCacheEntry> {
  return {
    ...bySpace,
    [spaceId]: updater(bySpace[spaceId] ?? emptyEntry()),
  };
}

export const useTeamEnvStore = create<TeamEnvStoreState>((set, get) => ({
  activeSpaceId: "",
  bySpace: {},

  setActiveSpaceId: (spaceId) => {
    const clean = spaceId.trim();
    if (get().activeSpaceId !== clean) {
      set({ activeSpaceId: clean });
    }
  },

  loadEnvironment: async (spaceId, options) => {
    const clean = spaceId.trim();
    if (!clean) return null;
    const current = get().bySpace[clean];
    if (!options?.force && current?.environment && Date.now() - current.fetchedAt < STALE_MS) {
      return current.environment;
    }
    set((state) => ({
      activeSpaceId: state.activeSpaceId || clean,
      bySpace: patchEntry(state.bySpace, clean, (entry) => ({
        ...entry,
        loading: true,
        error: "",
      })),
    }));
    try {
      const environment = await teamEnvAPI.getEnvironment(clean);
      set((state) => ({
        bySpace: patchEntry(state.bySpace, clean, (entry) => ({
          ...entry,
          environment,
          loading: false,
          error: "",
          fetchedAt: Date.now(),
        })),
      }));
      return environment;
    } catch (reason) {
      const message = errorText(reason);
      set((state) => ({
        bySpace: patchEntry(state.bySpace, clean, (entry) => ({
          ...entry,
          loading: false,
          error: message,
        })),
      }));
      return null;
    }
  },

  loadHistory: async (spaceId, page = "") => {
    const clean = spaceId.trim();
    if (!clean) return [];
    const key = page.trim() || "all";
    const result = await teamEnvAPI.listPermissionHistory(clean, {
      page: page.trim() || undefined,
      limit: 100,
    });
    const entries = result.entries ?? [];
    set((state) => ({
      bySpace: patchEntry(state.bySpace, clean, (entry) => ({
        ...entry,
        historyCanEdit: result.can_edit,
        historyByPage: {
          ...entry.historyByPage,
          [key]: entries,
        },
      })),
    }));
    return entries;
  },

  saveApprovalPolicy: async (spaceId, payload) => {
    const saved = await teamEnvAPI.saveApprovalPolicy(spaceId, payload);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? { ...entry.environment, approval_policy: saved }
          : entry.environment,
        fetchedAt: Date.now(),
      })),
    }));
    void get()
      .loadHistory(spaceId, "plain_policy")
      .catch(() => undefined);
    return saved;
  },

  restoreHistory: async (spaceId, historyId, summary) => {
    const result = await teamEnvAPI.restorePermissionHistory(spaceId, historyId, summary);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment:
          entry.environment && result.policy
            ? { ...entry.environment, approval_policy: result.policy }
            : entry.environment,
        fetchedAt: Date.now(),
      })),
    }));
    if (result.page !== "plain_policy" && typeof window !== "undefined") {
      window.dispatchEvent(
        new CustomEvent(spacePermissionsEvent, { detail: { space_id: spaceId } }),
      );
    }
    await Promise.allSettled([
      get().loadHistory(spaceId, result.page),
      get().loadHistory(spaceId, ""),
    ]);
    return result;
  },

  createSkill: async (spaceId, input) => {
    const created = await teamEnvAPI.createSkill(spaceId, input);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? {
              ...entry.environment,
              skills: [...entry.environment.skills, created].sort((a, b) =>
                a.name.localeCompare(b.name),
              ),
            }
          : entry.environment,
      })),
    }));
    return created;
  },

  updateSkill: async (spaceId, skillId, input) => {
    const updated = await teamEnvAPI.updateSkill(spaceId, skillId, input);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? {
              ...entry.environment,
              skills: entry.environment.skills
                .map((item) => (item.id === skillId ? updated : item))
                .sort((a, b) => a.name.localeCompare(b.name)),
            }
          : entry.environment,
      })),
    }));
    return updated;
  },

  deleteSkill: async (spaceId, skillId) => {
    await teamEnvAPI.deleteSkill(spaceId, skillId);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? {
              ...entry.environment,
              skills: entry.environment.skills.filter((item) => item.id !== skillId),
            }
          : entry.environment,
      })),
    }));
  },

  createMcpServer: async (spaceId, input) => {
    const created = await teamEnvAPI.createMcpServer(spaceId, input);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? {
              ...entry.environment,
              mcp_servers: [...entry.environment.mcp_servers, created].sort((a, b) =>
                a.name.localeCompare(b.name),
              ),
            }
          : entry.environment,
      })),
    }));
    return created;
  },

  updateMcpServer: async (spaceId, serverId, input) => {
    const updated = await teamEnvAPI.updateMcpServer(spaceId, serverId, input);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? {
              ...entry.environment,
              mcp_servers: entry.environment.mcp_servers
                .map((item) => (item.id === serverId ? updated : item))
                .sort((a, b) => a.name.localeCompare(b.name)),
            }
          : entry.environment,
      })),
    }));
    return updated;
  },

  deleteMcpServer: async (spaceId, serverId) => {
    await teamEnvAPI.deleteMcpServer(spaceId, serverId);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? {
              ...entry.environment,
              mcp_servers: entry.environment.mcp_servers.filter((item) => item.id !== serverId),
            }
          : entry.environment,
      })),
    }));
  },

  saveModelGuide: async (spaceId, payload) => {
    const saved = await teamEnvAPI.saveModelGuide(spaceId, payload);
    set((state) => ({
      bySpace: patchEntry(state.bySpace, spaceId, (entry) => ({
        ...entry,
        environment: entry.environment
          ? { ...entry.environment, model_guide: saved }
          : entry.environment,
        fetchedAt: Date.now(),
      })),
    }));
    return saved;
  },

  reset: () => set({ activeSpaceId: "", bySpace: {} }),
}));

/**
 * Resolves the active Space ID from explicit input, the team-env store, or the current window route.
 * Never guesses across unrelated Spaces.
 */
export function resolveActiveTeamEnvSpaceId(explicitSpaceId?: string): string {
  const direct = explicitSpaceId?.trim();
  if (direct) return direct;
  try {
    const fromWindow = spaceWindow().spaceId?.trim();
    if (fromWindow) return fromWindow;
  } catch {
    // Fallback if window context is unavailable in non-shell tests.
  }
  const fromStore = useTeamEnvStore.getState().activeSpaceId.trim();
  if (fromStore) return fromStore;
  if (typeof window !== "undefined") {
    const match = /^\/spaces\/([^/?#]+)/.exec(window.location.pathname);
    if (match?.[1]) {
      try {
        return decodeURIComponent(match[1]);
      } catch {
        return match[1];
      }
    }
  }
  return "";
}

/**
 * Returns the cached Space team model-selection guide for worker orchestration (TEAM-11).
 */
export function getCachedTeamModelGuide(
  explicitSpaceId?: string,
): { spaceId: string; content: string; revision: number } | null {
  const spaceId = resolveActiveTeamEnvSpaceId(explicitSpaceId);
  if (!spaceId) return null;
  const guide = useTeamEnvStore.getState().bySpace[spaceId]?.environment?.model_guide;
  const content = guide?.content?.trim() ?? "";
  if (!guide || !content) return null;
  return { spaceId, content, revision: guide.revision };
}

/**
 * Formats a history entry as readable plain-text lines for inspection and diffing.
 */
export function formatHistoryEntrySnapshot(entry: SpacePermissionHistoryEntry): string {
  if (entry.page === "plain_policy" && entry.plain_policy) {
    const p = entry.plain_policy;
    const lines: string[] = [];
    lines.push("# Space approval policy");
    if (p.environment.trim()) {
      lines.push("", "## Environment", p.environment.trim());
    }
    lines.push("", "## Ask first");
    if (p.ask_first.length) {
      for (const rule of p.ask_first) lines.push(`- ${rule}`);
    } else {
      lines.push("(none)");
    }
    lines.push("", "## Never allow");
    if (p.never_allow.length) {
      for (const rule of p.never_allow) lines.push(`- ${rule}`);
    } else {
      lines.push("(none)");
    }
    if (p.notes.trim()) {
      lines.push("", "## Notes", p.notes.trim());
    }
    return lines.join("\n");
  }
  return JSON.stringify(entry.rules ?? {}, null, 2);
}

/**
 * Builds a concise unified line diff between an older snapshot and a newer snapshot.
 */
export function buildRevisionDiffPreview(olderText: string, newerText: string): string {
  const older = olderText.split("\n");
  const newer = newerText.split("\n");
  const olderSet = new Set(older);
  const newerSet = new Set(newer);
  const diff: string[] = [];
  for (const line of older) {
    if (!newerSet.has(line)) diff.push(`- ${line}`);
  }
  for (const line of newer) {
    if (!olderSet.has(line)) diff.push(`+ ${line}`);
  }
  if (diff.length === 0) return "No content differences between these revisions.";
  return diff.join("\n");
}
