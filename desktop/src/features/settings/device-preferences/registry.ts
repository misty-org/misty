import { worktreePrefix } from "@misty/work/workspaces/worktree_names";
import definitions from "./definitions.json";
export type SettingOwnership = "device" | "resource";
type SettingsPlatform = "desktop";
export type PreferenceValue = string | number | boolean;
export type PreferenceValues = Record<string, PreferenceValue>;
interface SettingDefinition {
  id: string;
  label: string;
  page: string;
  section: string;
  key: string;
  default: PreferenceValue;
  owner: SettingOwnership;
  type: "string" | "number" | "boolean";
  platforms: SettingsPlatform[];
  keywords?: string[];
  enum?: string[];
  min?: number;
  max?: number;
  maxLength?: number;
  format?: "json";
}
export const settingDefinitions = definitions as SettingDefinition[];
type SettingSearchEntry = Pick<
  SettingDefinition,
  "id" | "label" | "page" | "owner" | "platforms" | "keywords"
>;
export const settingSearchEntries: SettingSearchEntry[] = [
  ...settingDefinitions,
  {
    id: "agents.payments.ask",
    label: "Ask before paying",
    page: "agents-permissions",
    owner: "device",
    platforms: ["desktop"],
    keywords: ["payments", "buy", "purchase", "approve"],
  },
  {
    id: "app.worktrees.agent_policy",
    label: "Agent worktree creation",
    page: "worktrees",
    owner: "device",
    platforms: ["desktop"],
    keywords: ["git", "worktree", "agent", "permission", "allow", "ask", "never"],
  },
];
export const definitionById = new Map(settingDefinitions.map((d) => [d.id, d]));
export function definitionForLegacy(section: string, key: string) {
  return settingDefinitions.find((d) => d.section === section && d.key === key);
}
export function validPreference(d: SettingDefinition, value: unknown): value is PreferenceValue {
  if (typeof value !== d.type) return false;
  if (d.id === "app.worktrees.branch_prefix" && worktreePrefix(value) === null) return false;
  if (
    typeof value === "number" &&
    (!Number.isFinite(value) ||
      (d.min !== undefined && value < d.min) ||
      (d.max !== undefined && value > d.max))
  )
    return false;
  if (
    typeof value === "string" &&
    (value.length > (d.maxLength ?? 4096) || (d.enum && !d.enum.includes(value)))
  )
    return false;
  if (d.format === "json") {
    try {
      const parsed: unknown = JSON.parse(String(value));
      if (!Array.isArray(parsed)) return false;
      if (d.id === "app.shortcuts.bindings")
        return parsed.every(
          (entry) =>
            entry &&
            typeof entry.commandId === "string" &&
            [entry.primary, entry.alternate].every(
              (slot) => slot === undefined || slot === null || typeof slot === "string",
            ),
        );
    } catch {
      return false;
    }
  }
  return true;
}
export function settingFits(id: string, value: unknown): value is PreferenceValue {
  const definition = definitionById.get(id);
  return Boolean(definition && validPreference(definition, value));
}
export function fromLegacy(d: SettingDefinition, value: unknown): PreferenceValue {
  return validPreference(d, value) ? value : d.default;
}
export function portableValues(document: Record<string, unknown>): PreferenceValues {
  const values: PreferenceValues = {};
  for (const d of settingDefinitions) {
    const section = document[d.section] as Record<string, unknown> | undefined;
    if (section?.[d.key] !== undefined) values[d.id] = fromLegacy(d, section[d.key]);
  }
  return values;
}
interface SettingRuntimeAdapter {
  read(document: Record<string, unknown>): PreferenceValue;
  write(document: Record<string, unknown>, value: PreferenceValue): void;
}
const runtimeAdapters = new Map<string, SettingRuntimeAdapter>(
  settingDefinitions.map((d) => [
    d.id,
    {
      read: (document) =>
        fromLegacy(d, (document[d.section] as Record<string, unknown> | undefined)?.[d.key]),
      write: (document, value) => {
        if (!validPreference(d, value)) throw new Error(`Invalid value for ${d.label}`);
        const section = document[d.section];
        document[d.section] = {
          ...(section && typeof section === "object" ? section : {}),
          [d.key]: value,
        };
      },
    },
  ]),
);
export function projectPreferences(document: Record<string, unknown>, values: PreferenceValues) {
  const result = structuredClone(document);
  for (const d of settingDefinitions) {
    runtimeAdapters
      .get(d.id)!
      .write(result, validPreference(d, values[d.id]) ? values[d.id] : d.default);
  }
  return result;
}
