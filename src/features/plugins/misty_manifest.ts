import { isSafeBrowserMatchPattern } from "./browser_scripts";
import { SKILL_LIMIT, type PluginSkillContribution } from "./skills";

export const MISTY_MANIFEST_FILENAME = "misty-extension.json";
export const TOOL_LIMIT = 64;

export type MistyToolContribution = {
  name: string;
  summary?: string;
  description?: string;
  safety: "read" | "write" | "destructive";
  inputSchema?: Record<string, unknown>;
};

export type MistyTuiPanelContribution = {
  id: string;
  title: string;
  ui: "tui";
  placement?: "popup" | "split" | "tab";
  command: string[];
};

export type MistyWorkerRuntime = "wasm" | "js-wasm" | "node" | "native";

export type MistyWorkerContribution = {
  runtime: MistyWorkerRuntime;
  entry: string;
};

export type MistyConnectorContribution = {
  id: string;
  name: string;
  openapi: string;
  allowedHosts?: string[];
  authSecretKey?: string;
};

export type MistyHookDecl = {
  event: string;
  onError?: "pass" | "deny";
  timeoutMs?: number;
};

export type MistyPageScriptContribution = {
  id: string;
  matches: string[];
  entry: string;
  css?: string;
  runAt: "document_start" | "document_idle";
};

export type MistyBrowserActionContribution = {
  id: string;
  title: string;
  icon?: string;
  popup: string;
  ui: "components" | "html";
};

export type MistyNativeCapability =
  | "sdk:room"
  | "tui:pane"
  | "space:read"
  | "network:http"
  | "browser:pageScript";

const MISTY_ONLY_HOOKS = new Set(["link.open.before"]);
const MISTY_ONLY_EVENTS = new Set([
  "pane.opened",
  "pane.closed",
  "pane.focused",
  "space.changed",
]);
const WORKER_RUNTIMES = new Set<MistyWorkerRuntime>(["wasm", "js-wasm", "node", "native"]);

const RESERVED_PUBLISHERS = new Set([
  "misty",
  "stablyai",
  "official",
  "anthropic",
  "openai",
  "github",
]);

const MISTY_V1_TOP_LEVEL_KEYS = new Set([
  "$schema",
  "manifestVersion",
  "id",
  "publisher",
  "name",
  "version",
  "description",
  "author",
  "repository",
  "homepage",
  "license",
  "icon",
  "screenshots",
  "categories",
  "keywords",
  "engines",
  "execution",
  "worker",
  "capabilities",
  "contributes",
]);

export function isReservedPublisher(publisher?: string, id?: string): boolean {
  const pub = publisher?.trim().toLowerCase() ?? "";
  if (pub && (RESERVED_PUBLISHERS.has(pub) || pub.startsWith("orca") || pub.startsWith("misty"))) {
    return true;
  }
  const slug = id?.trim().toLowerCase() ?? "";
  return slug.startsWith("orca-") || slug.startsWith("misty-");
}

function isSafeRelativePath(path: string): boolean {
  if (!path || path.startsWith("/") || path.includes("\\") || path.includes("\0")) return false;
  return !path.split("/").some((segment) => !segment || segment === "." || segment === "..");
}

function parseSkillContributions(raw: unknown): PluginSkillContribution[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new Error("contributes.skills must be an array.");
  if (raw.length > SKILL_LIMIT) {
    throw new Error(`contributes.skills cannot exceed ${SKILL_LIMIT} entries.`);
  }
  return raw.map((item) => {
    if (typeof item === "string") {
      if (!isSafeRelativePath(item)) throw new Error(`Invalid skill path: ${item}`);
      return { path: item };
    }
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      throw new Error("Each skill entry must be a path string or object with a path.");
    }
    const obj = item as Record<string, unknown>;
    const path = typeof obj.path === "string" ? obj.path : "";
    if (!isSafeRelativePath(path)) throw new Error(`Invalid skill path: ${path || "(empty)"}`);
    const id = typeof obj.id === "string" && obj.id.trim() ? obj.id.trim() : undefined;
    return { id, path };
  });
}

function parseToolContributions(raw: unknown): MistyToolContribution[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new Error("contributes.tools must be an array.");
  if (raw.length > TOOL_LIMIT) throw new Error(`contributes.tools cannot exceed ${TOOL_LIMIT}.`);
  return raw.map((item) => {
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      throw new Error("Each tool contribution must be an object.");
    }
    const obj = item as Record<string, unknown>;
    const name = typeof obj.name === "string" ? obj.name.trim() : "";
    if (!name || !/^[a-zA-Z0-9_.-]{1,64}$/.test(name)) {
      throw new Error(`Invalid tool name: ${name || "(empty)"}`);
    }
    const safety =
      obj.safety === "read" || obj.safety === "write" || obj.safety === "destructive"
        ? obj.safety
        : "write";
    return {
      name,
      summary: typeof obj.summary === "string" ? obj.summary.trim() : undefined,
      description: typeof obj.description === "string" ? obj.description.trim() : undefined,
      safety,
      inputSchema:
        obj.inputSchema && typeof obj.inputSchema === "object" && !Array.isArray(obj.inputSchema)
          ? (obj.inputSchema as Record<string, unknown>)
          : undefined,
    };
  });
}

function splitTuiPanels(raw: unknown): {
  standardPanels: unknown[];
  tuiPanels: MistyTuiPanelContribution[];
} {
  if (!Array.isArray(raw)) return { standardPanels: [], tuiPanels: [] };
  const standardPanels: unknown[] = [];
  const tuiPanels: MistyTuiPanelContribution[] = [];
  for (const item of raw) {
    if (item && typeof item === "object" && !Array.isArray(item)) {
      const obj = item as Record<string, unknown>;
      if (obj.ui === "tui") {
        const id = typeof obj.id === "string" ? obj.id.trim() : "";
        const title = typeof obj.title === "string" ? obj.title.trim() : "";
        const command = Array.isArray(obj.command)
          ? obj.command.filter((arg): arg is string => typeof arg === "string" && arg.length > 0)
          : [];
        if (!id || !title || !command.length) {
          throw new Error("TUI panel requires id, title, and a non-empty command array.");
        }
        const placement =
          obj.placement === "popup" || obj.placement === "split" || obj.placement === "tab"
            ? obj.placement
            : "popup";
        tuiPanels.push({ id, title, ui: "tui", placement, command });
        continue;
      }
    }
    standardPanels.push(item);
  }
  return { standardPanels, tuiPanels };
}

function extractSdkRoomEditors(raw: unknown): {
  cleanedEditors: unknown[];
  sdkRoomEditorIds: string[];
} {
  if (!Array.isArray(raw)) return { cleanedEditors: [], sdkRoomEditorIds: [] };
  const cleanedEditors: unknown[] = [];
  const sdkRoomEditorIds: string[] = [];
  for (const item of raw) {
    if (item && typeof item === "object" && !Array.isArray(item)) {
      const copy = { ...(item as Record<string, unknown>) };
      if (copy.sdkRoom === true && typeof copy.id === "string" && copy.id.trim()) {
        sdkRoomEditorIds.push(copy.id.trim());
      }
      delete copy.sdkRoom;
      cleanedEditors.push(copy);
    } else {
      cleanedEditors.push(item);
    }
  }
  return { cleanedEditors, sdkRoomEditorIds };
}

function parseWorkerSpec(raw: unknown): MistyWorkerContribution | undefined {
  if (raw === undefined) return undefined;
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    throw new Error("worker must be an object with runtime and entry.");
  }
  const obj = raw as Record<string, unknown>;
  const runtime = typeof obj.runtime === "string" ? (obj.runtime.trim() as MistyWorkerRuntime) : "";
  if (!WORKER_RUNTIMES.has(runtime as MistyWorkerRuntime)) {
    throw new Error(`Unsupported worker runtime: ${runtime || "(empty)"}`);
  }
  const entry = typeof obj.entry === "string" ? obj.entry.trim() : "";
  if (!isSafeRelativePath(entry)) {
    throw new Error(`Invalid worker entry path: ${entry || "(empty)"}`);
  }
  return { runtime: runtime as MistyWorkerRuntime, entry };
}

function parseConnectorContributions(raw: unknown): MistyConnectorContribution[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new Error("contributes.connectors must be an array.");
  return raw.map((item) => {
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      throw new Error("Each connector contribution must be an object.");
    }
    const obj = item as Record<string, unknown>;
    const id = typeof obj.id === "string" ? obj.id.trim() : "";
    const name = typeof obj.name === "string" ? obj.name.trim() : id;
    const openapi = typeof obj.openapi === "string" ? obj.openapi.trim() : "";
    if (!id || !/^[a-zA-Z0-9_.-]{1,64}$/.test(id)) {
      throw new Error(`Invalid connector id: ${id || "(empty)"}`);
    }
    if (!isSafeRelativePath(openapi)) {
      throw new Error(`Invalid connector OpenAPI path: ${openapi || "(empty)"}`);
    }
    const allowedHosts = Array.isArray(obj.allowedHosts)
      ? obj.allowedHosts.filter((h): h is string => typeof h === "string" && h.trim().length > 0)
      : undefined;
    const authSecretKey =
      typeof obj.authSecretKey === "string" && obj.authSecretKey.trim()
        ? obj.authSecretKey.trim()
        : undefined;
    return { id, name, openapi, allowedHosts, authSecretKey };
  });
}

function splitMistyHooks(raw: unknown): {
  orcaHooks: unknown[];
  mistyHooks: MistyHookDecl[];
} {
  if (!Array.isArray(raw)) return { orcaHooks: [], mistyHooks: [] };
  const orcaHooks: unknown[] = [];
  const mistyHooks: MistyHookDecl[] = [];
  for (const item of raw) {
    if (item && typeof item === "object" && !Array.isArray(item)) {
      const obj = item as Record<string, unknown>;
      const event = typeof obj.event === "string" ? obj.event.trim() : "";
      if (MISTY_ONLY_HOOKS.has(event)) {
        mistyHooks.push({
          event,
          onError: obj.onError === "deny" ? "deny" : "pass",
          timeoutMs: typeof obj.timeoutMs === "number" ? obj.timeoutMs : undefined,
        });
        continue;
      }
    }
    orcaHooks.push(item);
  }
  return { orcaHooks, mistyHooks };
}

function splitMistyEvents(raw: unknown): {
  orcaEvents: unknown[];
  mistyEvents: string[];
} {
  if (!Array.isArray(raw)) return { orcaEvents: [], mistyEvents: [] };
  const orcaEvents: unknown[] = [];
  const mistyEvents: string[] = [];
  for (const item of raw) {
    const name =
      typeof item === "string"
        ? item.trim()
        : item && typeof item === "object" && !Array.isArray(item)
          ? String((item as Record<string, unknown>).event ?? "").trim()
          : "";
    if (MISTY_ONLY_EVENTS.has(name)) {
      mistyEvents.push(name);
    } else {
      orcaEvents.push(item);
    }
  }
  return { orcaEvents, mistyEvents };
}

function parsePageScripts(raw: unknown): MistyPageScriptContribution[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new Error("contributes.pageScripts must be an array.");
  if (raw.length > 16) throw new Error("contributes.pageScripts cannot exceed 16 entries.");
  return raw.map((item) => {
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      throw new Error("Each pageScript contribution must be an object.");
    }
    const obj = item as Record<string, unknown>;
    const id = typeof obj.id === "string" ? obj.id.trim() : "";
    if (!id || !/^[a-zA-Z0-9_.-]{1,64}$/.test(id)) {
      throw new Error(`Invalid pageScript id: ${id || "(empty)"}`);
    }
    const entry = typeof obj.entry === "string" ? obj.entry.trim() : "";
    if (!isSafeRelativePath(entry)) {
      throw new Error(`Invalid pageScript entry path: ${entry || "(empty)"}`);
    }
    const css =
      typeof obj.css === "string" && obj.css.trim()
        ? obj.css.trim()
        : undefined;
    if (css && !isSafeRelativePath(css)) {
      throw new Error(`Invalid pageScript css path: ${css}`);
    }
    if (!Array.isArray(obj.matches) || obj.matches.length === 0 || obj.matches.length > 32) {
      throw new Error("pageScript requires 1..32 match patterns.");
    }
    const matches = obj.matches.map((pat) => {
      if (typeof pat !== "string" || !isSafeBrowserMatchPattern(pat)) {
        throw new Error(`Unsafe browser match pattern: ${String(pat)}`);
      }
      return pat.trim();
    });
    const runAt = obj.runAt === "document_start" ? "document_start" : "document_idle";
    return { id, matches, entry, ...(css ? { css } : {}), runAt };
  });
}

function parseBrowserActions(raw: unknown): MistyBrowserActionContribution[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new Error("contributes.browserActions must be an array.");
  if (raw.length > 8) throw new Error("contributes.browserActions cannot exceed 8 entries.");
  return raw.map((item) => {
    if (!item || typeof item !== "object" || Array.isArray(item)) {
      throw new Error("Each browserAction contribution must be an object.");
    }
    const obj = item as Record<string, unknown>;
    const id = typeof obj.id === "string" ? obj.id.trim() : "";
    const title = typeof obj.title === "string" ? obj.title.trim() : "";
    const popup = typeof obj.popup === "string" ? obj.popup.trim() : "";
    if (!id || !title || !isSafeRelativePath(popup)) {
      throw new Error("browserAction requires id, title, and a valid popup entry path.");
    }
    const ui = obj.ui === "html" ? "html" : "components";
    const icon = typeof obj.icon === "string" && obj.icon.trim() ? obj.icon.trim() : undefined;
    return { id, title, ...(icon ? { icon } : {}), popup, ui };
  });
}

export function normalizeMistyManifest(raw: unknown): {
  normalized: unknown;
  skills: PluginSkillContribution[];
  tuiPanels: MistyTuiPanelContribution[];
  sdkRoomEditorIds: string[];
  declaredTools: MistyToolContribution[];
  mistyCapabilities: MistyNativeCapability[];
  workerSpec?: MistyWorkerContribution;
  mistyHooks: MistyHookDecl[];
  mistyEvents: string[];
  connectors: MistyConnectorContribution[];
  pageScripts: MistyPageScriptContribution[];
  browserActions: MistyBrowserActionContribution[];
  browserScriptHosts: string[];
  mistyNative: boolean;
} {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return {
      normalized: raw,
      skills: [],
      tuiPanels: [],
      sdkRoomEditorIds: [],
      declaredTools: [],
      mistyCapabilities: [],
      workerSpec: undefined,
      mistyHooks: [],
      mistyEvents: [],
      connectors: [],
      pageScripts: [],
      browserActions: [],
      browserScriptHosts: [],
      mistyNative: false,
    };
  }
  const obj = raw as Record<string, unknown>;
  const engines =
    obj.engines && typeof obj.engines === "object" && !Array.isArray(obj.engines)
      ? (obj.engines as Record<string, unknown>)
      : undefined;
  const isMistyNative = obj.manifestVersion === 1 && typeof engines?.misty === "string";
  if (!isMistyNative) {
    return {
      normalized: raw,
      skills: [],
      tuiPanels: [],
      sdkRoomEditorIds: [],
      declaredTools: [],
      mistyCapabilities: [],
      workerSpec: undefined,
      mistyHooks: [],
      mistyEvents: [],
      connectors: [],
      pageScripts: [],
      browserActions: [],
      browserScriptHosts: [],
      mistyNative: false,
    };
  }

  for (const key of Object.keys(obj)) {
    if (!MISTY_V1_TOP_LEVEL_KEYS.has(key)) {
      throw new Error(`Unknown misty-extension.json field: ${key}`);
    }
  }
  if (!String(engines?.misty ?? "").trim()) {
    throw new Error("misty-extension.json requires engines.misty.");
  }

  const workerSpec = parseWorkerSpec(obj.worker);

  const rawContributes =
    obj.contributes && typeof obj.contributes === "object" && !Array.isArray(obj.contributes)
      ? { ...(obj.contributes as Record<string, unknown>) }
      : {};
  const skills = parseSkillContributions(rawContributes.skills);
  delete rawContributes.skills;

  const declaredTools = parseToolContributions(rawContributes.tools);
  delete rawContributes.tools;

  const connectors = parseConnectorContributions(rawContributes.connectors);
  delete rawContributes.connectors;

  const pageScripts = parsePageScripts(rawContributes.pageScripts);
  delete rawContributes.pageScripts;

  const browserActions = parseBrowserActions(rawContributes.browserActions);
  delete rawContributes.browserActions;

  if (rawContributes.envRecipes !== undefined) {
    const existingVm = Array.isArray(rawContributes.vmRecipes) ? rawContributes.vmRecipes : [];
    const envList = Array.isArray(rawContributes.envRecipes) ? rawContributes.envRecipes : [];
    rawContributes.vmRecipes = [...existingVm, ...envList];
    delete rawContributes.envRecipes;
  }

  const { orcaHooks, mistyHooks } = splitMistyHooks(rawContributes.hooks);
  if (rawContributes.hooks !== undefined) {
    if (orcaHooks.length) rawContributes.hooks = orcaHooks;
    else delete rawContributes.hooks;
  }

  const { orcaEvents, mistyEvents } = splitMistyEvents(rawContributes.events);
  if (rawContributes.events !== undefined) {
    if (orcaEvents.length) rawContributes.events = orcaEvents;
    else delete rawContributes.events;
  }

  const { standardPanels, tuiPanels } = splitTuiPanels(rawContributes.panels);
  if (rawContributes.panels !== undefined) {
    if (standardPanels.length) rawContributes.panels = standardPanels;
    else delete rawContributes.panels;
  }

  const { cleanedEditors, sdkRoomEditorIds } = extractSdkRoomEditors(rawContributes.customEditors);
  if (rawContributes.customEditors !== undefined) {
    rawContributes.customEditors = cleanedEditors;
  }

  const mistyCapabilities: MistyNativeCapability[] = [];
  const browserScriptHosts: string[] = [];
  const orcaCapabilities: unknown[] = [];
  for (const cap of Array.isArray(obj.capabilities) ? obj.capabilities : []) {
    const rec =
      cap && typeof cap === "object" && !Array.isArray(cap)
        ? (cap as Record<string, unknown>)
        : undefined;
    const kind = rec?.kind;
    if (
      kind === "sdk:room" ||
      kind === "tui:pane" ||
      kind === "space:read" ||
      kind === "network:http"
    ) {
      mistyCapabilities.push(kind);
    } else if (kind === "browser:pageScript") {
      mistyCapabilities.push(kind);
      if (Array.isArray(rec?.hosts)) {
        for (const h of rec.hosts) {
          if (typeof h !== "string" || !isSafeBrowserMatchPattern(h)) {
            throw new Error(`Unsafe browser:pageScript host pattern: ${String(h)}`);
          }
          if (!browserScriptHosts.includes(h.trim())) browserScriptHosts.push(h.trim());
        }
      }
    } else {
      orcaCapabilities.push(cap);
    }
  }
  for (const ps of pageScripts) {
    for (const pat of ps.matches) {
      if (!browserScriptHosts.includes(pat)) browserScriptHosts.push(pat);
    }
  }

  const executionRaw = obj.execution;
  const needsSandboxedUi =
    (Array.isArray(rawContributes.settings) && rawContributes.settings.length > 0) ||
    standardPanels.length > 0 ||
    cleanedEditors.length > 0 ||
    pageScripts.length > 0 ||
    browserActions.length > 0;
  let execution: "data" | "declarative" | "sandboxed-ui" | "trusted-worker" = "declarative";
  if (executionRaw === undefined || executionRaw === "declarative")
    execution = needsSandboxedUi ? "sandboxed-ui" : "declarative";
  else if (executionRaw === "data") execution = "data";
  else if (executionRaw === "sandboxed-ui") execution = "sandboxed-ui";
  else if (executionRaw === "worker") execution = "trusted-worker";
  else throw new Error(`Unsupported execution profile: ${String(executionRaw)}`);

  const rest = { ...obj };
  delete rest.worker;

  return {
    mistyNative: true,
    skills,
    tuiPanels,
    sdkRoomEditorIds,
    declaredTools,
    mistyCapabilities,
    workerSpec,
    mistyHooks,
    mistyEvents,
    connectors,
    pageScripts,
    browserActions,
    browserScriptHosts,
    normalized: {
      ...rest,
      manifestVersion: 2,
      execution,
      ...(execution === "trusted-worker" && workerSpec ? { main: workerSpec.entry } : {}),
      engines: {
        orca: typeof engines?.orca === "string" ? engines.orca : ">=1.4.300",
      },
      capabilities: orcaCapabilities,
      contributes: rawContributes,
    },
  };
}
