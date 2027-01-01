import { invoke } from "@api/native/invoke";
import type {
  McpConfigEntry,
  McpDeleteRequest,
  McpErrorCode,
  McpInspectResult,
  McpInventory,
  McpManagedListResponse,
  McpManagedServer,
  McpProbePlan,
  McpProbeResult,
  McpSaveRequest,
  McpSetToolEnabledRequest,
  McpToolsListResult,
} from "./types";

export class McpHubError extends Error {
  readonly code: McpErrorCode;
  constructor(code: McpErrorCode, message: string) {
    super(message);
    this.name = "McpHubError";
    this.code = code;
  }
}

function normalize(error: unknown): McpHubError {
  if (error instanceof McpHubError) return error;
  if (typeof error === "object" && error !== null) {
    const record = error as { code?: unknown; message?: unknown };
    return new McpHubError(
      typeof record.code === "string" ? (record.code as McpErrorCode) : "internal",
      typeof record.message === "string" ? record.message : String(error),
    );
  }
  return new McpHubError("internal", String(error));
}

async function call<T>(command: string, args: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw normalize(error);
  }
}

export interface McpAddRequest {
  engine: string;
  name: string;
  ifAbsent?: boolean;
  target:
    { transport: "stdio"; command: string; args: string[] } | { transport: "http"; url: string };
  env: [string, string][];
  headers: [string, string][];
}

export const mcpAPI = {
  add: (request: McpAddRequest): Promise<void> => call<void>("engine_mcp_add", { request }),
  remove: (engine: string, name: string): Promise<void> =>
    call<void>("engine_mcp_remove", { engine, name }),
  inventory: (workspace: string | null): Promise<McpInventory> =>
    call<McpInventory>("engine_mcp_inventory", { workspace }),
  setEnabled: (
    entry: McpConfigEntry,
    enabled: boolean,
    workspace: string | null,
  ): Promise<McpConfigEntry> =>
    call<McpConfigEntry>("engine_mcp_set_enabled", {
      request: { entryId: entry.id, enabled, version: entry.version, workspace },
    }),
  reveal: (path: string, workspace: string | null): Promise<void> =>
    call<void>("engine_mcp_reveal", { request: { path, workspace } }),
  probePlan: (entry: McpConfigEntry, workspace: string | null): Promise<McpProbePlan> =>
    call<McpProbePlan>("engine_mcp_probe_plan", { request: { entryId: entry.id, workspace } }),
  probe: (
    entry: McpConfigEntry,
    workspace: string | null,
    planFingerprint?: string,
  ): Promise<McpProbeResult> =>
    call<McpProbeResult>("engine_mcp_probe", {
      request: { entryId: entry.id, workspace, planFingerprint },
    }),
  managedList: (): Promise<McpManagedListResponse> =>
    call<McpManagedListResponse>("engine_mcp_managed_list", {}),
  inspect: (entryId: string, workspace: string | null): Promise<McpInspectResult> =>
    call<McpInspectResult>("engine_mcp_inspect", { entryId, workspace }),
  save: (request: McpSaveRequest): Promise<McpManagedServer | null> =>
    call<McpManagedServer | null>("engine_mcp_save", { request }),
  deleteServer: (request: McpDeleteRequest): Promise<void> =>
    call<void>("engine_mcp_delete", { request }),
  setManagedEnabled: (id: string, enabled: boolean): Promise<void> =>
    call<void>("engine_mcp_set_managed_enabled", { id, enabled }),
  toolsList: (
    entryId: string,
    workspace: string | null,
    planFingerprint?: string,
  ): Promise<McpToolsListResult> =>
    call<McpToolsListResult>("engine_mcp_tools_list", {
      request: { entryId, workspace, planFingerprint },
    }),
  setToolEnabled: (request: McpSetToolEnabledRequest): Promise<string[]> =>
    call<string[]>("engine_mcp_set_tool_enabled", { request }),
};
