import type { PluginHostHandler } from "./types";

const AUTOMATIONS_STORAGE_KEY = "misty.plugin.automations.v1";

interface StoredAutomation {
  id: string;
  ownerPluginId: string;
  creationKey?: string;
  name: string;
  agent: string;
  prompt: string;
  projectId: string | null;
  hostId: string | null;
  workspaceId: string | null;
  workspaceMode: "existing" | "new-per-run";
  schedule: string | null;
  timezone: string;
  enabled: boolean;
  nextRunAt: number | null;
  lastRunAt: number | null;
}

let memoryStore: StoredAutomation[] | null = null;

function loadAutomations(): StoredAutomation[] {
  if (memoryStore !== null) return memoryStore;
  if (typeof localStorage === "undefined") {
    memoryStore = [];
    return memoryStore;
  }
  try {
    const raw = localStorage.getItem(AUTOMATIONS_STORAGE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    memoryStore = Array.isArray(parsed) ? (parsed as StoredAutomation[]) : [];
  } catch {
    memoryStore = [];
  }
  return memoryStore;
}

function saveAutomations(list: StoredAutomation[]): void {
  memoryStore = list;
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(AUTOMATIONS_STORAGE_KEY, JSON.stringify(list));
  } catch {
    // Ignore storage quota errors in restricted environments.
  }
}

export function clearPluginAutomationsForTest(): void {
  memoryStore = [];
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.removeItem(AUTOMATIONS_STORAGE_KEY);
    } catch {
      // Ignore
    }
  }
}

export const automationHandlers: Record<
  "automation.list" | "automation.create" | "automation.update" | "automation.delete",
  PluginHostHandler
> = {
  "automation.list": (_raw, ctx) => {
    const list = loadAutomations();
    const slice = list.slice(0, 200);
    return {
      ok: true,
      value: {
        automations: slice.map((item) => ({
          id: item.id,
          name: item.name,
          agent: item.agent,
          prompt: item.prompt.slice(0, 4096),
          promptTruncated: item.prompt.length > 4096,
          projectId: item.projectId,
          hostId: item.hostId,
          workspaceId: item.workspaceId,
          workspaceMode: item.workspaceMode,
          schedule: item.schedule,
          timezone: item.timezone,
          enabled: item.enabled,
          nextRunAt: item.nextRunAt,
          lastRunAt: item.lastRunAt,
          createdByThisPlugin: item.ownerPluginId === ctx.installId,
        })),
        truncated: list.length > 200,
      },
    };
  },

  "automation.create": (raw, ctx) => {
    const params = raw as {
      name: string;
      prompt: string;
      agent: string;
      projectId?: string;
      hostId?: string;
      workspaceId?: string;
      schedule: string;
      timezone?: string;
      enabled?: boolean;
      creationKey?: string;
    };
    const list = [...loadAutomations()];
    if (params.creationKey) {
      const existing = list.find(
        (item) => item.ownerPluginId === ctx.installId && item.creationKey === params.creationKey,
      );
      if (existing) {
        return { ok: true, value: { automationId: existing.id } };
      }
    }
    const id = `auto_${crypto.randomUUID()}`;
    list.push({
      id,
      ownerPluginId: ctx.installId,
      creationKey: params.creationKey,
      name: params.name,
      agent: params.agent,
      prompt: params.prompt,
      projectId: params.projectId ?? null,
      hostId: params.hostId ?? null,
      workspaceId: params.workspaceId ?? null,
      workspaceMode: params.workspaceId ? "existing" : "new-per-run",
      schedule: params.schedule,
      timezone: params.timezone ?? "UTC",
      enabled: params.enabled !== false,
      nextRunAt: null,
      lastRunAt: null,
    });
    saveAutomations(list);
    return { ok: true, value: { automationId: id } };
  },

  "automation.update": async (raw, ctx) => {
    const params = raw as {
      automationId: string;
      name?: string;
      prompt?: string;
      schedule?: string;
      timezone?: string;
      enabled?: boolean;
    };
    const list = [...loadAutomations()];
    const index = list.findIndex((item) => item.id === params.automationId);
    if (index === -1) {
      return {
        ok: false,
        code: "unavailable",
        error: `Automation '${params.automationId}' was not found.`,
      };
    }
    const current = list[index]!;
    if (current.ownerPluginId !== ctx.installId) {
      const approved = await ctx.services.confirm(
        `${ctx.pluginName} wants to modify automation "${current.name}".`,
      );
      if (!approved) {
        return { ok: true, value: { updated: false, reason: "cancelled" } };
      }
    }
    list[index] = {
      ...current,
      ...(params.name !== undefined ? { name: params.name } : {}),
      ...(params.prompt !== undefined ? { prompt: params.prompt } : {}),
      ...(params.schedule !== undefined ? { schedule: params.schedule } : {}),
      ...(params.timezone !== undefined ? { timezone: params.timezone } : {}),
      ...(params.enabled !== undefined ? { enabled: params.enabled } : {}),
    };
    saveAutomations(list);
    return { ok: true, value: { updated: true } };
  },

  "automation.delete": async (raw, ctx) => {
    const { automationId } = raw as { automationId: string };
    const list = [...loadAutomations()];
    const index = list.findIndex((item) => item.id === automationId);
    if (index === -1) {
      return {
        ok: false,
        code: "unavailable",
        error: `Automation '${automationId}' was not found.`,
      };
    }
    const current = list[index]!;
    if (current.ownerPluginId !== ctx.installId) {
      const approved = await ctx.services.confirm(
        `${ctx.pluginName} wants to delete automation "${current.name}".`,
      );
      if (!approved) {
        return { ok: true, value: { deleted: false, reason: "cancelled" } };
      }
    }
    list.splice(index, 1);
    saveAutomations(list);
    return { ok: true, value: { deleted: true } };
  },
};
