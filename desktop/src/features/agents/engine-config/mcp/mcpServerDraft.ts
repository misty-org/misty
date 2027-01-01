import { OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import type {
  McpAuthMode,
  McpInspectResult,
  McpKeyValueInput,
  McpSaveRequest,
  McpTransportKind,
} from "./types";

export type TransportGroup = "remote" | "stdio";

export interface KvDraftRow {
  id: string;
  key: string;
  value: string;
  /** True when editing an existing saved secret whose current value is intentionally hidden. */
  savedHidden: boolean;
}

export interface ArgDraftRow {
  id: string;
  value: string;
}

/** An MCP server as the form edits it. */
export interface McpServerDraft {
  transportGroup: TransportGroup;
  remoteProtocol: "http" | "sse";
  name: string;
  url: string;
  authMode: McpAuthMode;
  bearerToken: string;
  hasSavedBearer: boolean;
  clearSavedBearer: boolean;
  headers: KvDraftRow[];
  command: string;
  args: ArgDraftRow[];
  envRows: KvDraftRow[];
  selectedEngines: string[];
}

export const newServerDraft = (): McpServerDraft => ({
  transportGroup: "remote",
  remoteProtocol: "http",
  name: "",
  url: "",
  authMode: "none",
  bearerToken: "",
  hasSavedBearer: false,
  clearSavedBearer: false,
  headers: [],
  command: "",
  args: [],
  envRows: [],
  selectedEngines: [...OFFERED_ENGINES],
});

let rowCounter = 0;
function nextRowId(): string {
  rowCounter += 1;
  return `row-${rowCounter}`;
}

export const newArgRow = (value = ""): ArgDraftRow => ({ id: nextRowId(), value });

export const newKvRow = (key = "", value = ""): KvDraftRow => ({
  id: nextRowId(),
  key,
  value,
  savedHidden: false,
});

const savedKvRow = (key: string): KvDraftRow => ({ ...newKvRow(key), savedHidden: true });

const VALID_SERVER_NAME = /^[a-zA-Z0-9_][a-zA-Z0-9_-]{0,63}$/;
const VALID_KEY_NAME = /^[a-zA-Z0-9_][a-zA-Z0-9_-]{0,127}$/;

/** What a saved server fills the form with. Its secrets stay hidden. */
export function draftOfSaved(info: McpInspectResult): Partial<McpServerDraft> {
  const shared = {
    name: info.name,
    selectedEngines: info.engines.length ? info.engines : [...OFFERED_ENGINES],
  };
  if (info.transport === "stdio")
    return {
      ...shared,
      transportGroup: "stdio",
      command: info.command ?? "",
      args: info.args.map((value) => newArgRow(value)),
      envRows: info.envKeys.map(savedKvRow),
    };
  return {
    ...shared,
    transportGroup: "remote",
    remoteProtocol: info.transport === "sse" ? "sse" : "http",
    url: info.url ?? "",
    authMode: info.authMode,
    hasSavedBearer: info.hasBearer,
    clearSavedBearer: false,
    bearerToken: "",
    headers: info.headerKeys
      .filter((key) => !(info.authMode === "bearer" && key.toLowerCase() === "authorization"))
      .map(savedKvRow),
  };
}

function kvRowsOf(value: unknown): KvDraftRow[] | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  return Object.entries(value).map(([key, entry]) => newKvRow(key, String(entry ?? "")));
}

/** What a pasted JSON config fills the form with. Throws when it isn't JSON. */
export function draftOfJson(text: string, currentName: string): Partial<McpServerDraft> {
  const parsed = JSON.parse(text) as Record<string, unknown>;
  let serverName = currentName;
  let body: Record<string, unknown> = parsed;
  if (
    parsed.mcpServers &&
    typeof parsed.mcpServers === "object" &&
    !Array.isArray(parsed.mcpServers)
  ) {
    const entries = Object.entries(parsed.mcpServers as Record<string, unknown>);
    if (entries[0] && entries[0][1] && typeof entries[0][1] === "object") {
      serverName = entries[0][0];
      body = entries[0][1] as Record<string, unknown>;
    }
  }
  const draft: Partial<McpServerDraft> = {};
  const cleanedName = serverName
    .replace(/[^a-zA-Z0-9_-]/g, "-")
    .replace(/^-+/, "")
    .slice(0, 64);
  if (cleanedName) draft.name = cleanedName;
  if (typeof body.url === "string" && body.url.trim()) {
    draft.transportGroup = "remote";
    draft.url = body.url.trim();
    draft.remoteProtocol = body.type === "sse" ? "sse" : "http";
    const headers = kvRowsOf(body.headers);
    if (headers?.length) {
      draft.authMode = "headers";
      draft.headers = headers;
    }
  } else if (typeof body.command === "string" && body.command.trim()) {
    draft.transportGroup = "stdio";
    draft.command = body.command.trim();
    if (Array.isArray(body.args)) draft.args = body.args.map((arg) => newArgRow(String(arg)));
    const envRows = kvRowsOf(body.env);
    if (envRows) draft.envRows = envRows;
  }
  return draft;
}

/** The request that saves a draft, or what is still wrong with it. */
export function buildSaveRequest(
  draft: McpServerDraft,
  entryId: string | null,
  /** The engines of a server kept in a CLI's own config, which the form doesn't change. */
  cliEngines: string[] | null,
): { error: string } | { request: McpSaveRequest } {
  const {
    transportGroup,
    remoteProtocol,
    name,
    url,
    authMode,
    bearerToken,
    hasSavedBearer,
    clearSavedBearer,
    headers,
    command,
    args,
    envRows,
    selectedEngines,
  } = draft;
  const cleanName = name.trim();
  if (!VALID_SERVER_NAME.test(cleanName)) {
    return {
      error:
        "Use letters, numbers, dashes, or underscores for the server name (up to 64 characters).",
    };
  }
  if (cleanName.toLowerCase() === "misty") {
    return { error: "Misty's own server name is reserved." };
  }
  if (!cliEngines && selectedEngines.length === 0) {
    return { error: "Enable at least one target engine." };
  }

  const transport: McpTransportKind = transportGroup === "stdio" ? "stdio" : remoteProtocol;

  if (transport === "stdio") {
    const cleanCommand = command.trim();
    if (!cleanCommand) {
      return { error: "Enter the command executable to launch." };
    }
    const cleanArgs = args.map((row) => row.value).filter((value) => value.length > 0);
    const envPayload: McpKeyValueInput[] = [];
    for (const row of envRows) {
      const key = row.key.trim();
      if (!key && !row.value) continue;
      if (!VALID_KEY_NAME.test(key)) {
        return { error: `Invalid environment variable name "${key}".` };
      }
      if (row.value) {
        envPayload.push({ key, value: row.value });
      } else if (row.savedHidden) {
        envPayload.push({ key, value: null });
      } else {
        return { error: `Enter a value for environment variable "${key}".` };
      }
    }
    return {
      request: {
        entryId: entryId ?? undefined,
        name: cleanName,
        transport: "stdio",
        command: cleanCommand,
        args: cleanArgs,
        env: envPayload,
        headers: [],
        authMode: "none",
        engines: cliEngines ?? selectedEngines,
      },
    };
  }

  const cleanUrl = url.trim();
  if (!cleanUrl) {
    return { error: "Enter the remote server's HTTPS URL." };
  }
  try {
    const parsed = new URL(cleanUrl);
    const isLocal =
      parsed.hostname === "localhost" ||
      parsed.hostname.endsWith(".localhost") ||
      parsed.hostname === "127.0.0.1" ||
      parsed.hostname === "::1" ||
      parsed.hostname === "[::1]";
    if (parsed.protocol !== "https:" && !(parsed.protocol === "http:" && isLocal)) {
      return {
        error: "Remote MCP servers must use https:// (or http://localhost for local development).",
      };
    }
    if (parsed.username || parsed.password) {
      return {
        error:
          "Remove credentials from the URL and configure Bearer token, headers, or OAuth instead.",
      };
    }
  } catch {
    return { error: "Enter a valid URL such as https://mcp.example.com/mcp." };
  }

  const headerPayload: McpKeyValueInput[] = [];
  if (authMode === "headers") {
    for (const row of headers) {
      const key = row.key.trim();
      if (!key && !row.value) continue;
      if (!VALID_KEY_NAME.test(key)) {
        return { error: `Invalid header name "${key}".` };
      }
      if (row.value) {
        headerPayload.push({ key, value: row.value });
      } else if (row.savedHidden) {
        headerPayload.push({ key, value: null });
      } else {
        return { error: `Enter a value for header "${key}".` };
      }
    }
  }

  if (authMode === "bearer" && !bearerToken.trim() && !(hasSavedBearer && !clearSavedBearer)) {
    return { error: "Enter a bearer token or choose another authentication mode." };
  }

  return {
    request: {
      entryId: entryId ?? undefined,
      name: cleanName,
      transport,
      url: cleanUrl,
      args: [],
      env: [],
      headers: headerPayload,
      authMode,
      bearerToken: authMode === "bearer" && bearerToken.trim() ? bearerToken.trim() : null,
      keepExistingBearer:
        authMode === "bearer" && hasSavedBearer && !clearSavedBearer && !bearerToken.trim(),
      engines: cliEngines ?? selectedEngines,
    },
  };
}
