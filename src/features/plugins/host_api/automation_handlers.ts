import type { PluginHostHandler } from "./types";

const AUTOMATIONS_STORAGE_KEY = "misty.plugin.automations.v1";

export interface PluginAutomationRecord {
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

const CRON_PRESETS: Record<string, string> = {
  "@hourly": "0 * * * *",
  "@daily": "0 0 * * *",
  "@midnight": "0 0 * * *",
  "@weekly": "0 0 * * 0",
  "@monthly": "0 0 1 * *",
};

function parseCronField(
  field: string,
  min: number,
  max: number,
  wrapSeven = false,
): Set<number> | null {
  const out = new Set<number>();
  for (const part of field.split(",")) {
    const trimmed = part.trim();
    if (!trimmed) return null;
    const [rangePart, stepPart, extra] = trimmed.split("/");
    if (extra !== undefined || !rangePart) return null;
    const step = stepPart === undefined ? 1 : Number(stepPart);
    if (!Number.isInteger(step) || step <= 0) return null;
    let start: number;
    let end: number;
    if (rangePart === "*") {
      start = min;
      end = max;
    } else if (rangePart.includes("-")) {
      const [lo, hi, more] = rangePart.split("-");
      if (more !== undefined) return null;
      start = Number(lo);
      end = Number(hi);
    } else {
      start = Number(rangePart);
      end = stepPart === undefined ? start : max;
    }
    const maxBound = wrapSeven ? 7 : max;
    if (
      !Number.isInteger(start) ||
      !Number.isInteger(end) ||
      start < min ||
      end > maxBound ||
      start > end
    ) {
      return null;
    }
    for (let v = start; v <= end; v += step) {
      out.add(wrapSeven && v === 7 ? 0 : v);
    }
  }
  return out.size > 0 ? out : null;
}

export function computeNextCronRun(
  schedule: string | null | undefined,
  fromMs = Date.now(),
): number | null {
  if (typeof schedule !== "string") return null;
  const trimmed = schedule.trim();
  if (!trimmed) return null;
  const expanded = CRON_PRESETS[trimmed.toLowerCase()] ?? trimmed;
  const fields = expanded.split(/\s+/);
  if (fields.length !== 5) return null;
  const minutes = parseCronField(fields[0]!, 0, 59);
  const hours = parseCronField(fields[1]!, 0, 23);
  const doms = parseCronField(fields[2]!, 1, 31);
  const months = parseCronField(fields[3]!, 1, 12);
  const dows = parseCronField(fields[4]!, 0, 6, true);
  if (!minutes || !hours || !doms || !months || !dows) return null;

  const cursor = new Date(Math.floor(fromMs / 60_000) * 60_000 + 60_000);
  const limitMs = fromMs + 366 * 24 * 60 * 60_000;
  let guard = 0;

  while (cursor.getTime() <= limitMs && guard < 100_000) {
    guard += 1;
    if (!months.has(cursor.getUTCMonth() + 1)) {
      cursor.setUTCMonth(cursor.getUTCMonth() + 1, 1);
      cursor.setUTCHours(0, 0, 0, 0);
      continue;
    }
    if (!doms.has(cursor.getUTCDate()) || !dows.has(cursor.getUTCDay())) {
      cursor.setUTCDate(cursor.getUTCDate() + 1);
      cursor.setUTCHours(0, 0, 0, 0);
      continue;
    }
    if (!hours.has(cursor.getUTCHours())) {
      cursor.setUTCHours(cursor.getUTCHours() + 1, 0, 0, 0);
      continue;
    }
    if (!minutes.has(cursor.getUTCMinutes())) {
      cursor.setUTCMinutes(cursor.getUTCMinutes() + 1, 0, 0);
      continue;
    }
    return cursor.getTime();
  }
  return null;
}

let memoryStore: PluginAutomationRecord[] | null = null;
let automationRunner: ((record: PluginAutomationRecord) => Promise<void> | void) | null = null;

export function setPluginAutomationRunner(
  runner: ((record: PluginAutomationRecord) => Promise<void> | void) | null,
): void {
  automationRunner = runner;
}

function loadAutomations(): PluginAutomationRecord[] {
  if (memoryStore !== null) return memoryStore;
  if (typeof localStorage === "undefined") {
    memoryStore = [];
    return memoryStore;
  }
  try {
    const raw = localStorage.getItem(AUTOMATIONS_STORAGE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    memoryStore = Array.isArray(parsed) ? (parsed as PluginAutomationRecord[]) : [];
  } catch {
    memoryStore = [];
  }
  return memoryStore;
}

function saveAutomations(list: PluginAutomationRecord[]): void {
  memoryStore = list;
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(AUTOMATIONS_STORAGE_KEY, JSON.stringify(list));
  } catch {
    // Ignore storage quota errors in restricted environments.
  }
}

export async function tickDuePluginAutomations(nowMs = Date.now()): Promise<number> {
  const list = [...loadAutomations()];
  const due: PluginAutomationRecord[] = [];
  let changed = false;
  for (let i = 0; i < list.length; i += 1) {
    const item = list[i]!;
    if (!item.enabled || item.nextRunAt === null || item.nextRunAt > nowMs) continue;
    const updated: PluginAutomationRecord = {
      ...item,
      lastRunAt: nowMs,
      nextRunAt: computeNextCronRun(item.schedule, nowMs),
    };
    list[i] = updated;
    due.push(updated);
    changed = true;
  }
  if (!changed) return 0;
  saveAutomations(list);
  for (const item of due) {
    if (!automationRunner) continue;
    try {
      await automationRunner(item);
    } catch {
      // Runner failures must not block subsequent scheduled automations.
    }
  }
  return due.length;
}

export function clearPluginAutomationsForTest(): void {
  memoryStore = [];
  automationRunner = null;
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
    const enabled = params.enabled !== false;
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
      enabled,
      nextRunAt: enabled ? computeNextCronRun(params.schedule) : null,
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
    const nextEnabled = params.enabled !== undefined ? params.enabled : current.enabled;
    const nextSchedule = params.schedule !== undefined ? params.schedule : current.schedule;
    const scheduleOrEnabledChanged = params.schedule !== undefined || params.enabled !== undefined;
    list[index] = {
      ...current,
      ...(params.name !== undefined ? { name: params.name } : {}),
      ...(params.prompt !== undefined ? { prompt: params.prompt } : {}),
      ...(params.schedule !== undefined ? { schedule: params.schedule } : {}),
      ...(params.timezone !== undefined ? { timezone: params.timezone } : {}),
      ...(params.enabled !== undefined ? { enabled: params.enabled } : {}),
      ...(scheduleOrEnabledChanged
        ? { nextRunAt: nextEnabled ? computeNextCronRun(nextSchedule) : null }
        : {}),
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
