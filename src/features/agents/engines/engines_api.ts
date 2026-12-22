import { refreshCachedResource, useCachedResource } from "@/api/cache/cached_resource";
import { OFFERED_ENGINES } from "@/features/engine-config/channels";
import { supportedGemini } from "@/features/engine-config/gemini";
import { invoke } from "@/native/invoke";
import { spaceWindow } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { modelName, rememberModelNames } from "./model_names";

export interface EngineInfo {
  id: string;
  name: string;
  installed: boolean;
  version: string | null;
  supportsImages?: boolean;
  supportsPrivateAttachments?: boolean;
  supportsPrivateWorktrees?: boolean;
  supportsPrivateComparisonFiles?: boolean;
  supportsWorkerWorktrees?: boolean;
  supportsTopLevelWorkerWorktrees?: boolean;
  supportsWorkerRepositorySelection?: boolean;
  supportsPrivateScratch?: boolean;
  supportsMcp?: boolean;
  supportsWebSearch?: boolean;
  supportsEffort?: boolean;
  modes?: Array<{ id: string; label: string; kind: "asks" | "edits" | "plans" | "no_asking" }>;
}

export { mistyEngine } from "./misty_engine";

const enginesKey = "engines/list";
const loadEngines = () =>
  invoke<EngineInfo[]>("engines_list").then((engines) =>
    OFFERED_ENGINES.flatMap((id) => engines.find((engine) => engine.id === id) ?? []).map(
      (engine) => {
        if (engine.id !== "gemini") return engine;
        const usable = engine.installed && supportedGemini(engine.version);
        return {
          ...engine,
          supportsMcp: usable && engine.supportsMcp,
          supportsEffort: false,
          supportsPrivateAttachments: false,
          supportsPrivateScratch: usable && Boolean(engine.supportsPrivateScratch),
          supportsWorkerWorktrees: usable && Boolean(engine.supportsWorkerWorktrees),
          supportsTopLevelWorkerWorktrees: false,
          supportsWorkerRepositorySelection: false,
          supportsPrivateWorktrees: false,
          supportsPrivateComparisonFiles: false,
          modes: usable
            ? engine.modes?.filter(({ kind, id }) => kind === "asks" && id === "default")
            : [],
        };
      },
    ),
  );

export const listEngines = () =>
  refreshCachedResource(enginesKey, loadEngines, "device", { join: true });

export const useEnginesList = () =>
  useCachedResource(enginesKey, loadEngines, { persist: "device" });

export interface EngineModel {
  id: string;
  label: string;
  detail?: string | null;
  runs?: string | null;
  efforts?: EngineEffort[] | null;
  defaultEffort?: string | null;
  contextWindow?: number | null;
  section?: "main" | "more" | null;
  fast?: { label: string; tier: string } | null;
  notice?: string | null;
  default: boolean;
}

export interface EngineEffort {
  id: string;
  name?: string;
  description?: string;
  badge?: string;
}

export async function listEngineModels(engine: string): Promise<EngineModel[]> {
  if (engine === "gemini") return [];
  const [models, settings] = await Promise.all([
    invoke<EngineModel[]>("engine_models", { engine }),
    invoke<{ customModels?: Record<string, string[]> }>("engine_settings_get").catch(() => null),
  ]);
  const known = new Set(models.map((model) => model.id));
  const added = (settings?.customModels?.[engine] ?? [])
    .filter((id) => id.trim() && !known.has(id))
    .map((id): EngineModel => ({ id, label: id, default: false }));
  const all = [...models, ...added].map((model) => ({
    ...model,
    label: modelName(model.label ?? "", model.id),
  }));
  rememberModelNames(all);
  return all;
}

const modelCache = new Map<string, Promise<EngineModel[]>>();
if (typeof window !== "undefined")
  window.addEventListener("misty:engine-channels-changed", () => modelCache.clear());

export function engineModels(engine: string): Promise<EngineModel[]> {
  let pending = modelCache.get(engine);
  if (!pending) {
    pending = listEngineModels(engine).catch(() => []);
    modelCache.set(engine, pending);
  }
  return pending;
}

const ACCOUNT_LISTED = new Set(["codex"]);

export function usablePick(
  engine: string,
  models: readonly EngineModel[] | undefined,
  id: string,
): string {
  if (engine === "gemini") return "";
  if (!id || !ACCOUNT_LISTED.has(engine) || !models?.length) return id;
  return models.some((model) => model.id === id) ? id : "";
}

export function modelNamed(
  models: readonly EngineModel[] | undefined,
  id: string,
): EngineModel | undefined {
  return id ? models?.find((model) => model.id === id) : models?.find((model) => model.default);
}

interface FoundFile {
  path: string;
  relative: string;
  isDir: boolean;
}

export const findFiles = (folder: string, query: string) =>
  invoke<FoundFile[]>("project_find_files", { account: agentAccountId(), folder, query });

export interface EngineCatalogItem {
  name: string;
  description: string;
  source: string;
  insert: string;
  argumentHint?: string;
  runs?: string;
}

export interface EngineCatalog {
  commands: EngineCatalogItem[];
  skills: EngineCatalogItem[];
}

const CATALOG_TTL_MS = 5 * 60_000;
const catalogCache = new Map<string, { expiresAt: number; value: Promise<EngineCatalog> }>();

export function engineCatalog(engine: string, folder: string): Promise<EngineCatalog> {
  if (!engine) return Promise.resolve({ commands: [], skills: [] });
  const key = `${engine}\n${folder}`;
  const now = Date.now();
  const cached = catalogCache.get(key);
  if (cached && cached.expiresAt > now) return cached.value;

  const value = invoke<EngineCatalog>("engine_catalog", {
    account: agentAccountId(),
    engine,
    folder,
  }).catch(() => {
    catalogCache.delete(key);
    return { commands: [], skills: [] };
  });

  catalogCache.set(key, { expiresAt: now + CATALOG_TTL_MS, value });
  return value;
}

export const currentSpaceKey = () => spaceWindow().spaceId ?? "";

export const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
