import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { validJiraSite } from "@misty/work/git/tracker_references";

export interface JiraSiteEntry {
  id: string;
  siteUrl: string;
  label: string;
  active?: boolean;
}

export interface JiraFieldDefinition {
  key: string;
  name: string;
  required: boolean;
  type: "string" | "number" | "array" | "option";
}

export interface JiraFieldValidationResult {
  valid: boolean;
  missing: Array<{ key: string; message: string }>;
}

const emptySites: JiraSiteEntry[] = [];

function normalizeSiteUrl(raw: string): string | null {
  const trimmed = raw.trim().replace(/\/+$/, "");
  if (!validJiraSite(trimmed)) return null;
  return trimmed;
}

function normalizeSites(raw: unknown): JiraSiteEntry[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out: JiraSiteEntry[] = [];
  const seenUrls = new Set<string>();
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const row = item as Partial<JiraSiteEntry>;
    const siteUrl = typeof row.siteUrl === "string" ? normalizeSiteUrl(row.siteUrl) : null;
    if (!siteUrl || seenUrls.has(siteUrl.toLowerCase())) continue;
    seenUrls.add(siteUrl.toLowerCase());
    out.push({
      id: typeof row.id === "string" && row.id.trim() ? row.id.trim() : `jira-${out.length + 1}`,
      siteUrl,
      label:
        typeof row.label === "string" && row.label.trim()
          ? row.label.trim().slice(0, 64)
          : new URL(siteUrl).hostname,
      ...(row.active === true ? { active: true } : {}),
    });
  }
  return out;
}

const siteStorage = createDeviceSettingMap<JiraSiteEntry[]>({
  scope: "tracker.jira-sites.v1",
  normalize: normalizeSites,
});

export function useJiraSites(scope: string | undefined): JiraSiteEntry[] {
  return siteStorage.useEntry(scope) ?? emptySites;
}

export function getJiraSites(scope: string): JiraSiteEntry[] {
  return siteStorage.get(scope) ?? emptySites;
}

export function addJiraSite(scope: string, siteUrl: string, label?: string): JiraSiteEntry {
  const normalized = normalizeSiteUrl(siteUrl);
  if (!normalized) {
    throw new Error("Enter a Jira Cloud site such as https://your-team.atlassian.net.");
  }
  const existing = getJiraSites(scope);
  const duplicate = existing.find((s) => s.siteUrl.toLowerCase() === normalized.toLowerCase());
  if (duplicate) {
    selectJiraSite(scope, duplicate.id);
    return { ...duplicate, active: true };
  }
  const created: JiraSiteEntry = {
    id: `jira-${crypto.randomUUID()}`,
    siteUrl: normalized,
    label: label?.trim() ? label.trim().slice(0, 64) : new URL(normalized).hostname,
    active: true,
  };
  siteStorage.set(scope, (prev = emptySites) => [
    ...prev.map((item) => ({ ...item, active: false })),
    created,
  ]);
  return created;
}

export function selectJiraSite(scope: string, id: string): void {
  siteStorage.set(scope, (prev = emptySites) =>
    prev.map((item) => ({ ...item, active: item.id === id })),
  );
}

export function removeJiraSite(scope: string, id: string): void {
  siteStorage.set(scope, (prev = emptySites) => {
    const remaining = prev.filter((item) => item.id !== id);
    if (remaining.length > 0 && !remaining.some((item) => item.active)) {
      remaining[0] = { ...remaining[0], active: true };
    }
    return remaining;
  });
}

export function validateRequiredJiraFields(
  fields: readonly JiraFieldDefinition[],
  values: Readonly<Record<string, unknown>>,
): JiraFieldValidationResult {
  const missing: Array<{ key: string; message: string }> = [];

  for (const field of fields) {
    if (!field.required) continue;
    const val = values[field.key];
    let ok = false;
    switch (field.type) {
      case "string":
        ok = typeof val === "string" && val.trim().length > 0;
        break;
      case "number":
        ok = typeof val === "number" && Number.isFinite(val);
        break;
      case "array":
        ok = Array.isArray(val) && val.length > 0;
        break;
      case "option":
        if (typeof val === "string") {
          ok = val.trim().length > 0;
        } else if (val && typeof val === "object") {
          const obj = val as { id?: unknown; value?: unknown };
          ok =
            (typeof obj.id === "string" && obj.id.trim().length > 0) ||
            (typeof obj.value === "string" && obj.value.trim().length > 0);
        }
        break;
    }
    if (!ok) {
      missing.push({
        key: field.key,
        message: `${field.name || field.key} is required.`,
      });
    }
  }

  return { valid: missing.length === 0, missing };
}
