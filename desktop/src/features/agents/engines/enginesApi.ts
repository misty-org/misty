import { refreshCachedResource, useCachedResource } from "@api/cache/cachedResource";
import { OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { supportedGemini } from "@features/agents/engine-config/gemini";
import { invoke } from "@api/native/invoke";
import { spaceWindow } from "@app/windows";
import { agentAccountId } from "@features/agents/personal/agentAccount";
import {
  mayBeChatCommand,
  type ChatCommand,
  type ListedCommand,
} from "@misty/agent-kit/composer/chatCommands";
import type { EngineCatalog } from "@misty/agent-kit/composer/engineCatalogTypes";
import type { EngineInfo, EngineModel } from "@misty/agent-kit/engines/engineModels";
import { modelName, rememberModelNames } from "@misty/agent-kit/engines/modelNames";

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
          supportsWorkerWorktrees: usable && Boolean(engine.supportsWorkerWorktrees),
          supportsTopLevelWorkerWorktrees: false,
          supportsWorkerRepositorySelection: false,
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

export interface FoundFile {
  path: string;
  relative: string;
  isDir: boolean;
}

export const findFiles = (folder: string, query: string) =>
  invoke<FoundFile[]>("project_find_files", { account: agentAccountId(), folder, query });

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

/** Reads one of Misty's commands in what was typed, or null when the message is for the agent. */
export const readChatCommand = (text: string, engine: string): Promise<ChatCommand | null> =>
  mayBeChatCommand(text)
    ? invoke<ChatCommand | null>("chat_command", { text, engine })
    : Promise.resolve(null);

const listedCommands = new Map<string, Promise<ListedCommand[]>>();

/** Misty's own commands in a chat with this agent. They only change with the app. */
export function chatCommandList(engine: string): Promise<ListedCommand[]> {
  const known = listedCommands.get(engine);
  if (known) return known;
  const list = invoke<ListedCommand[]>("chat_commands", { engine }).catch(() => {
    listedCommands.delete(engine);
    return [];
  });
  listedCommands.set(engine, list);
  return list;
}

export const currentSpaceKey = () => spaceWindow().spaceId ?? "";

export const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
