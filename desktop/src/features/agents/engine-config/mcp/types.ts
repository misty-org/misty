export type McpEngineId = "claude" | "codex" | "grok" | "agy";

export type McpConfigSource =
  | "claude_user"
  | "claude_local"
  | "claude_project"
  | "codex_user"
  | "codex_project"
  | "grok_user"
  | "grok_project"
  | "agy_user"
  | "agy_project";

export type McpEngineSupport = "native" | "plugin" | "none";

export type McpTransportKind = "http" | "sse" | "stdio";

export type McpAuthMode = "none" | "bearer" | "headers" | "oauth";

export interface McpSourceInfo {
  source: McpConfigSource;
  path: string;
  exists: boolean;
}

export interface McpConfigEntry {
  id: string;
  engine: McpEngineId;
  name: string;
  source: McpConfigSource;
  scope: "user" | "project";
  workspaceFile: boolean;
  path: string;
  format: "json" | "toml" | "yaml";
  enabled: boolean;
  transport: string | null;
  command: string | null;
  argsCount: number;
  url: string | null;
  envKeys: string[];
  headerKeys: string[];
  writable: boolean;
  readonlyReason: string | null;
  readonlyReasonCode?: string | null;
  version: string;
}

interface McpSourceError {
  source: string;
  path: string;
  message: string;
}

export interface McpConfigSection {
  entries: McpConfigEntry[];
  errors: McpSourceError[];
}

export type McpRuntimeStatus =
  "ready" | "no_session" | "session_ended" | "unsupported" | "unavailable";

export interface McpRuntimeEntry {
  name: string;
  status: string | null;
  builtin: boolean;
  toolNames: string[];
  resourcesCount: number;
  templatesCount: number;
}

export interface McpRuntimeSection {
  status: McpRuntimeStatus;
  reason: string | null;
  workspace: string | null;
  sessionId: string | null;
  collectedAt: number | null;
  entries: McpRuntimeEntry[];
}

export interface McpEngineInventory {
  id: McpEngineId;
  available: boolean;
  support: McpEngineSupport;
  sources: McpSourceInfo[];
  config: McpConfigSection;
  runtime: McpRuntimeSection;
}

export interface McpInventory {
  engines: McpEngineInventory[];
  collectedAt: number;
}

export type McpErrorCode =
  | "readonly"
  | "conflict"
  | "not_found"
  | "format"
  | "permission"
  | "invalid_input"
  | "unsupported"
  | "internal";

export type McpProbeStatus = "connected" | "needs_auth" | "failed" | "unsupported";

export interface McpProbePlan {
  kind: "stdio" | "http" | "unknown";
  command: string | null;
  args: string[];
  cwd: string | null;
  envKeys: string[];
  url: string | null;
  headerKeys: string[];
  fingerprint: string;
}

export interface McpProbeResult {
  status: McpProbeStatus;
  message: string | null;
  tools: string[];
  toolCount: number;
  serverName: string | null;
  protocolVersion: string | null;
  elapsedMs: number;
}

export interface McpManagedServer {
  id: string;
  entryId: string;
  name: string;
  transport: McpTransportKind;
  url: string | null;
  command: string | null;
  args: string[];
  envKeys: string[];
  headerKeys: string[];
  hasBearer: boolean;
  authMode: McpAuthMode;
  engines: string[];
  enabled: boolean;
  updatedAt: number;
  disabledTools: string[];
}

export interface McpManagedListResponse {
  servers: McpManagedServer[];
  disabledToolsByServer: Record<string, string[]>;
}

export interface McpInspectResult {
  entryId: string;
  origin: "managed" | "cli";
  name: string;
  transport: McpTransportKind;
  url: string | null;
  command: string | null;
  args: string[];
  envKeys: string[];
  headerKeys: string[];
  hasBearer: boolean;
  authMode: McpAuthMode;
  engines: string[];
  enabled: boolean;
  writable: boolean;
  readonlyReason: string | null;
}

export interface McpKeyValueInput {
  key: string;
  /** `null` preserves an existing saved/sealed value when editing. */
  value: string | null;
}

export interface McpSaveRequest {
  entryId?: string | null;
  name: string;
  transport: McpTransportKind;
  url?: string | null;
  command?: string | null;
  args: string[];
  env: McpKeyValueInput[];
  headers: McpKeyValueInput[];
  authMode?: McpAuthMode;
  bearerToken?: string | null;
  keepExistingBearer?: boolean;
  engines: string[];
  enabled?: boolean;
}

export interface McpDeleteRequest {
  entryId: string;
  engine?: string;
  name?: string;
}

/** A server someone asked to remove, with the name the confirmation shows. */
export type McpDeleteTarget = McpDeleteRequest & { name: string };

export interface McpDiscoveredTool {
  name: string;
  title: string | null;
  description: string | null;
  readOnly: boolean;
  destructive: boolean;
  hasUi: boolean;
  enabled: boolean;
}

export interface McpToolsListResult {
  status: McpProbeStatus;
  message: string | null;
  serverName: string | null;
  protocolVersion: string | null;
  instructions: string | null;
  tools: McpDiscoveredTool[];
  toolCount: number;
  elapsedMs: number;
  supportsOauth: boolean;
}

export interface McpSetToolEnabledRequest {
  serverKey: string;
  serverName: string;
  engine?: string;
  toolNames: string[];
  enabled: boolean;
}
