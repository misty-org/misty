import { invoke } from "@/shared/platform/native_invoke";
import type { ThemeFiles } from "./themes";

export const ENV_RECIPE_MAX_BYTES = 128 * 1024;
export const ENV_RECIPE_WARNING =
  "Elevated Trust: This extension declares environment recipe commands (create, suspend, resume, destroy) that run locally via your container or VM provider after content-hash approval.";

const RECIPE_ID_PATTERN = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const ALLOWED_RECIPE_KEYS = new Set([
  "schemaVersion",
  "id",
  "name",
  "description",
  "checkoutMode",
  "create",
  "suspend",
  "resume",
  "destroy",
]);

export type ParsedEnvRecipe = {
  id: string;
  name: string;
  description?: string;
  checkoutMode?: "orca-worktree" | "provisioned-root";
  create: string;
  suspend?: string;
  resume?: string;
  destroy?: string;
  destroyDisabled?: boolean;
};

export type EnvRecipeEntry = {
  path: string;
  raw: string;
  recipe: ParsedEnvRecipe;
};

export type EnvRecipeCommandItem = {
  phase: "create" | "suspend" | "resume" | "destroy";
  command: string;
};

function parseCommand(value: unknown, label: string): string {
  if (typeof value !== "string") throw new Error(`${label} must be a string.`);
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > 32 * 1024 || trimmed.includes("\0")) {
    throw new Error(`${label} must be 1..32768 characters without NUL bytes.`);
  }
  return trimmed;
}

export function parseEnvRecipeArtifact(raw: string): ParsedEnvRecipe {
  if (raw.includes("\0") || new TextEncoder().encode(raw).length > ENV_RECIPE_MAX_BYTES) {
    throw new Error("Environment recipe must be UTF-8 JSON up to 128 KB.");
  }
  const parsed: unknown = JSON.parse(raw);
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error("Environment recipe must be a JSON object.");
  }
  const obj = parsed as Record<string, unknown>;
  for (const key of Object.keys(obj)) {
    if (!ALLOWED_RECIPE_KEYS.has(key)) {
      throw new Error(`Unknown environment recipe field: ${key}`);
    }
  }
  if (obj.schemaVersion !== 1) {
    throw new Error("Environment recipe requires schemaVersion 1.");
  }
  const id = typeof obj.id === "string" ? obj.id : "";
  if (!RECIPE_ID_PATTERN.test(id)) {
    throw new Error(`Invalid environment recipe id "${id}".`);
  }
  const name = typeof obj.name === "string" ? obj.name.trim() : "";
  if (!name || name.length > 128) {
    throw new Error("Environment recipe requires a name (1..128 chars).");
  }
  let description: string | undefined;
  if (obj.description !== undefined) {
    if (
      typeof obj.description !== "string" ||
      !obj.description.trim() ||
      obj.description.trim().length > 1024
    ) {
      throw new Error("Environment recipe description must be 1..1024 chars.");
    }
    description = obj.description.trim();
  }
  let checkoutMode: "orca-worktree" | "provisioned-root" | undefined;
  if (obj.checkoutMode !== undefined) {
    if (obj.checkoutMode !== "orca-worktree" && obj.checkoutMode !== "provisioned-root") {
      throw new Error(`Unsupported checkoutMode "${String(obj.checkoutMode)}".`);
    }
    checkoutMode = obj.checkoutMode;
  }
  const create = parseCommand(obj.create, "create");
  const hasSuspend = obj.suspend !== undefined;
  const hasResume = obj.resume !== undefined;
  if (hasSuspend !== hasResume) {
    throw new Error("suspend and resume must be declared together.");
  }
  const suspend = hasSuspend ? parseCommand(obj.suspend, "suspend") : undefined;
  const resume = hasResume ? parseCommand(obj.resume, "resume") : undefined;
  let destroy: string | undefined;
  let destroyDisabled = false;
  if (obj.destroy !== undefined) {
    if (obj.destroy === "none") destroyDisabled = true;
    else destroy = parseCommand(obj.destroy, "destroy");
  }
  return {
    id,
    name,
    create,
    ...(description ? { description } : {}),
    ...(checkoutMode ? { checkoutMode } : {}),
    ...(suspend ? { suspend } : {}),
    ...(resume ? { resume } : {}),
    ...(destroy ? { destroy } : {}),
    ...(destroyDisabled ? { destroyDisabled: true } : {}),
  };
}

export function listEnvRecipeCommands(recipe: ParsedEnvRecipe): EnvRecipeCommandItem[] {
  return [
    { phase: "create", command: recipe.create },
    ...(recipe.suspend ? [{ phase: "suspend" as const, command: recipe.suspend }] : []),
    ...(recipe.resume ? [{ phase: "resume" as const, command: recipe.resume }] : []),
    ...(recipe.destroy
      ? [{ phase: "destroy" as const, command: recipe.destroy }]
      : recipe.destroyDisabled
        ? [{ phase: "destroy" as const, command: "none" }]
        : []),
  ];
}

export function readEnvRecipes(
  paths: readonly string[],
  files: ThemeFiles,
  assets: ThemeFiles,
): { recipes: EnvRecipeEntry[]; issues: string[] } {
  const recipes: EnvRecipeEntry[] = [];
  const issues: string[] = [];
  for (const path of paths) {
    const raw = Object.hasOwn(files, path) ? files[path] : undefined;
    if (typeof raw !== "string") {
      issues.push(`Environment recipe requires ${path}. Import the plugin folder.`);
      continue;
    }
    try {
      const recipe = parseEnvRecipeArtifact(raw);
      assets[path] = raw;
      recipes.push({ path, raw, recipe });
    } catch (err) {
      issues.push(
        `Invalid environment recipe ${path}: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  }
  return { recipes, issues };
}

export async function sha256Hex(text: string): Promise<string> {
  const bytes = new TextEncoder().encode(text);
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

export async function approveEnvRecipe(
  installId: string,
  recipeId: string,
  contentHash: string,
): Promise<boolean> {
  try {
    await invoke("ext_env_recipe_approve", { installId, recipeId, contentHash });
    return true;
  } catch {
    return false;
  }
}

export async function runEnvRecipe(args: {
  installId: string;
  recipeJson: string;
  approvedHash: string;
  phase: "create" | "suspend" | "resume" | "destroy";
  workspaceDir: string;
}): Promise<{ ok: boolean; status?: number | null; stdout?: string; stderr?: string }> {
  return invoke("ext_env_recipe_run", args);
}

export async function detectEnvRecipeProvider(): Promise<{
  provider: string | null;
  available: boolean;
}> {
  try {
    return await invoke("ext_env_recipe_provider", {});
  } catch {
    return { provider: null, available: false };
  }
}
