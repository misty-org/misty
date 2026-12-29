import rawCatalog from "./actions_generated.json" with { type: "json" };
import type { ActionSafety, DomainSpec } from "./router.js";
import { WINDOW_ACTIONS, type WindowAction } from "./window_actions_generated.js";

export { WINDOW_ACTIONS, type WindowAction };

export type ReadSensitivity = "public" | "private" | "outside";
export type ActionHome = "host" | "window" | "browser";
export type ActionCallers = "both" | "chat_only" | "bot_only";
export type ActionExecution =
  | "host_server"
  | "host_local"
  | "host_browser"
  | "window"
  | "desktop_app"
  | "disallowed";
export type UndoKind = "none" | "reverse_action" | "earlier_version" | "trash";
export type ResultAudience = "owner_only" | "space_members" | "external";
export type FixedLimit = "none" | "always_ask" | "never_for_bots" | "never";

export interface CatalogPermissionSpec {
  page: string;
  rule: string;
}

export interface CatalogActionSpec {
  id: string;
  domain: string;
  action: string;
  title: string;
  summary: string;
  safety: ActionSafety;
  idempotent: boolean;
  read_sensitivity: ReadSensitivity;
  home: ActionHome;
  callers: ActionCallers;
  execution: ActionExecution;
  undo: UndoKind;
  audience: ResultAudience;
  fixed_limit: FixedLimit;
  allowed_fields: readonly string[];
  required_fields: readonly string[];
  card_covered: boolean;
  ask_read_only: boolean;
  permission: CatalogPermissionSpec | null;
  starts_more: boolean;
  private_rule: boolean;
  input_schema: Record<string, unknown>;
  output_schema: Record<string, unknown>;
}

export interface ActionCatalogDocument {
  version: number;
  valid_desktop_pages: readonly string[];
  writable_setting_allowlist: readonly string[];
  window_actions: readonly WindowAction[];
  actions: readonly CatalogActionSpec[];
}

export const ACTION_CATALOG = rawCatalog as unknown as ActionCatalogDocument;

export const VALID_DESKTOP_PAGES: ReadonlySet<string> = new Set(ACTION_CATALOG.valid_desktop_pages);

export const WRITABLE_SETTING_ALLOWLIST: ReadonlySet<string> = new Set(
  ACTION_CATALOG.writable_setting_allowlist,
);

const byKey = new Map<string, CatalogActionSpec>();
const byDomain = new Map<string, CatalogActionSpec[]>();

for (const spec of ACTION_CATALOG.actions) {
  const key = `${spec.domain}.${spec.action}`;
  byKey.set(key, spec);
  const existing = byDomain.get(spec.domain);
  if (existing) existing.push(spec);
  else byDomain.set(spec.domain, [spec]);
}

/** Legacy removed actions that are permanently disallowed alongside catalog `fixed_limit: "never"`. */
const REMOVED_LEGACY_ACTIONS: ReadonlySet<string> = new Set([
  "spaces.delete",
  "spaces.channel_delete",
  "spaces.message_delete",
  "library.delete",
  "library.version_delete",
  "library.set_visibility",
  "teams.delete",
  "teams.task_delete",
  "memory.delete",
]);

export const PERMANENTLY_DISALLOWED_ACTIONS: ReadonlySet<string> = new Set([
  ...REMOVED_LEGACY_ACTIONS,
  ...ACTION_CATALOG.actions
    .filter((spec) => spec.fixed_limit === "never")
    .map((spec) => `${spec.domain}.${spec.action}`),
]);

export function getCatalogAction(domain: string, action: string): CatalogActionSpec | undefined {
  return byKey.get(`${domain}.${action}`);
}

export function requireCatalogAction(domain: string, action: string): CatalogActionSpec {
  const spec = getCatalogAction(domain, action);
  if (!spec) {
    throw new Error(`Action "${domain}.${action}" is missing from actions_generated.json.`);
  }
  if (spec.fixed_limit === "never") {
    throw new Error(`Action "${domain}.${action}" is permanently disallowed by Misty.`);
  }
  return spec;
}

export function getCatalogDomainActions(domain: string): readonly CatalogActionSpec[] {
  return (byDomain.get(domain) ?? []).filter((spec) => spec.fixed_limit !== "never");
}

export function isPermanentlyDisallowed(domain: string, action: string): boolean {
  return PERMANENTLY_DISALLOWED_ACTIONS.has(`${domain}.${action}`);
}

/**
 * Validates that every registered window domain and action matches `actions_generated.json` verbatim:
 * zero permanently disallowed actions, matching safety tiers, exact field sets, and strict schemas.
 */
export function validateDomainsAgainstCatalog<TCtx>(domains: readonly DomainSpec<TCtx>[]): void {
  const errors: string[] = [];

  for (const domain of domains) {
    const expectedSpecs = getCatalogDomainActions(domain.name);
    if (expectedSpecs.length === 0) {
      errors.push(`Domain "${domain.name}" has no permitted actions in actions_generated.json.`);
      continue;
    }

    const expectedNames = new Set(expectedSpecs.map((spec) => spec.action));
    const actualNames = new Set<string>();

    for (const action of domain.actions) {
      const fullName = `${domain.name}.${action.name}`;
      if (isPermanentlyDisallowed(domain.name, action.name)) {
        errors.push(`Permanently disallowed action "${fullName}" must not be registered.`);
        continue;
      }
      actualNames.add(action.name);

      const spec = getCatalogAction(domain.name, action.name);
      if (!spec) {
        errors.push(`Registered action "${fullName}" is not in actions_generated.json.`);
        continue;
      }

      const safety = action.safety ?? (action.readOnly ? "read" : "write");
      if (safety !== spec.safety) {
        errors.push(`Action "${fullName}" safety "${safety}" does not match catalog "${spec.safety}".`);
      }

      if (action.inputSchema.additionalProperties !== false) {
        errors.push(`Action "${fullName}" must set additionalProperties: false.`);
      }

      const propKeys = Object.keys((action.inputSchema.properties ?? {}) as Record<string, unknown>).sort();
      const allowedKeys = [...spec.allowed_fields].sort();
      if (propKeys.join(",") !== allowedKeys.join(",")) {
        errors.push(
          `Action "${fullName}" properties [${propKeys.join(", ")}] do not match catalog allowed_fields [${allowedKeys.join(", ")}].`,
        );
      }

      const requiredKeys = Array.isArray(action.inputSchema.required)
        ? [...(action.inputSchema.required as string[])].sort()
        : [];
      const expectedRequired = [...spec.required_fields].sort();
      if (requiredKeys.join(",") !== expectedRequired.join(",")) {
        errors.push(
          `Action "${fullName}" required [${requiredKeys.join(", ")}] do not match catalog required_fields [${expectedRequired.join(", ")}].`,
        );
      }
    }

    for (const expectedName of expectedNames) {
      if (!actualNames.has(expectedName)) {
        errors.push(`Catalog action "${domain.name}.${expectedName}" is missing from router.`);
      }
    }
  }

  if (errors.length > 0) {
    throw new Error(`Tool catalog parity failed:\n- ${errors.join("\n- ")}`);
  }
}
