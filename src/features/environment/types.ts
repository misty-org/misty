export type EnvironmentSource =
  | "default"
  | "preset"
  | "workspace"
  | "repo_config"
  | "session";

export type ApplyTiming = "immediate" | "next_turn" | "new_session";

export type ApprovalPolicyMode =
  | "supervised"
  | "accept_edits"
  | "auto"
  | "plan"
  | "full_access";

export type ReasoningEffort = "low" | "medium" | "high" | "max";

export type DiagnosticSeverity = "info" | "warning" | "blocked";

export type DeviceKind = "local" | "remote";

export function normalizeDeviceKind(raw?: string | null): DeviceKind {
  const normalized = (raw ?? "").trim().toLowerCase();
  if (
    normalized === "remote" ||
    normalized === "paired" ||
    normalized === "ssh" ||
    normalized === "cloud_vm"
  ) {
    return "remote";
  }
  return "local";
}

export type AuthState = "signed_in" | "signed_out" | "expired" | "unknown";

export interface HostProviderStatus {
  id: string;
  installed: boolean;
  version?: string | null;
  authState: AuthState;
  checkedAtMs: number;
  setupHint?: string | null;
}

export interface SandboxConfig {
  /** Human label reported by the host, e.g. "Default", "Strict", "Container". */
  profile?: string;
  approvalPolicy: ApprovalPolicyMode;
  allowedFolders: string[];
}

export interface HostEnvironmentSummary {
  deviceId: string;
  deviceName: string;
  kind: DeviceKind;
  root?: string | null;
  sandboxProfile?: string | null;
  approvalPolicy: ApprovalPolicyMode;
  allowedFolders: string[];
  requiredProviders: string[];
  path: string;
  loaded: boolean;
}

export interface EnvironmentTomlDraft {
  deviceId: string;
  deviceName: string;
  kind: DeviceKind;
  root: string;
  sandboxProfile: string;
  approvalPolicy: ApprovalPolicyMode;
  allowedFolders: string[];
  providers: string[];
}

export type DiagnosticKind =
  | "missing_folder_grant"
  | "untrusted_script"
  | "missing_browser_site_grant"
  | "policy_capped_by_device"
  | "missing_provider"
  | "provider_not_installed"
  | "provider_signed_out"
  | "provider_auth_expired"
  | "missing_credential"
  | "missing_mcp"
  | "missing_connector"
  | "device_offline"
  | "checkout_missing"
  | "cloud_vm_key_expired";

export interface EnvironmentDiagnostic {
  kind: DiagnosticKind;
  severity: DiagnosticSeverity;
  field: keyof EnvironmentSpec | "device" | "checkout" | "scripts";
  message: string;
  target?: string;
}

export interface ListDelta {
  add?: string[];
  remove?: string[];
}

export interface EnvironmentSpec {
  preferredDeviceId?: string;
  provider?: string;
  model?: string;
  reasoningEffort?: ReasoningEffort;
  approvalPolicy?: ApprovalPolicyMode;
  customInstructions?: string;
  workspaceMemoryEnabled?: boolean;
  workspaceMemoryPath?: string;
  workspaceMemoryGitTracked?: boolean;
  additionalFolders?: string[];
  mcpServers?: string[];
  connectors?: string[];
  skills?: string[];
  browserSites?: string[];
  compactionModel?: string;
  completionPolicy?: "human_review" | "auto_complete";
}

export interface EnvironmentPreset {
  presetId: string;
  name: string;
  description?: string;
  spec: EnvironmentSpec;
  revision: number;
  updatedAt: number;
}

export interface WorkspaceEnvironmentOverride {
  workspaceId: string;
  presetId?: string | null;
  spec: Partial<EnvironmentSpec>;
  listDeltas?: {
    additionalFolders?: ListDelta;
    mcpServers?: ListDelta;
    connectors?: ListDelta;
    skills?: ListDelta;
    browserSites?: ListDelta;
  };
  updatedAt: number;
}

export interface SessionEnvironmentOverride {
  sessionId: string;
  deviceId?: string;
  spec: Partial<EnvironmentSpec>;
  listDeltas?: {
    additionalFolders?: ListDelta;
    mcpServers?: ListDelta;
    connectors?: ListDelta;
    skills?: ListDelta;
    browserSites?: ListDelta;
  };
  updatedAt: number;
}

export interface RepoScriptConfigSummary {
  sourceFile?: string;
  sha256?: string;
  trustedOnDevice?: boolean;
  setup?: string;
  dev?: string;
  settle?: string;
  customScripts?: Record<string, string>;
}

export interface DeviceReality {
  deviceId: string;
  deviceName: string;
  kind: DeviceKind;
  online: boolean;
  remoteControl?: boolean;
  sandbox?: SandboxConfig;
  providerStatuses?: HostProviderStatus[];
  maxApprovalPolicy: ApprovalPolicyMode;
  installedProviders: string[];
  authenticatedProviders: string[];
  grantedFolders: Array<{
    path: string;
    access: "read" | "read_write";
  }>;
  installedMcpServers: string[];
  authenticatedConnectors: string[];
  approvedBrowserSites: string[];
  checkoutPath?: string | null;
  isGit: boolean;
  branch?: string | null;
  worktreeName?: string | null;
  cloudVmKeyExpired?: boolean;
}

export interface ResolvedField<T> {
  value: T;
  source: EnvironmentSource;
  presetName?: string;
  overridden: boolean;
  inheritedValue?: T;
  inheritedSource?: EnvironmentSource;
  applyTiming: ApplyTiming;
  blockedReason?: string;
}

export interface ResolvedEnvironment {
  sessionId: string;
  workspaceId: string;
  checkoutId: string;
  presetId: string | null;
  presetName: string | null;
  device: ResolvedField<{
    deviceId: string;
    deviceName: string;
    kind: DeviceKind;
    online: boolean;
    sandbox: SandboxConfig;
  }>;
  workingDirectory: ResolvedField<string | null>;
  isGit: boolean;
  branch: string | null;
  worktreeName: string | null;
  provider: ResolvedField<string>;
  model: ResolvedField<string>;
  reasoningEffort: ResolvedField<ReasoningEffort>;
  approvalPolicy: ResolvedField<ApprovalPolicyMode>;
  customInstructions: ResolvedField<string>;
  workspaceMemoryEnabled: ResolvedField<boolean>;
  workspaceMemoryPath: ResolvedField<string>;
  workspaceMemoryGitTracked: ResolvedField<boolean>;
  additionalFolders: ResolvedField<string[]>;
  grantedAdditionalFolders: string[];
  pendingAdditionalFolders: string[];
  mcpServers: ResolvedField<string[]>;
  connectors: ResolvedField<string[]>;
  skills: ResolvedField<string[]>;
  browserSites: ResolvedField<string[]>;
  approvedBrowserSites: string[];
  pendingBrowserSites: string[];
  compactionModel: ResolvedField<string>;
  completionPolicy: ResolvedField<"human_review" | "auto_complete">;
  repoScripts: RepoScriptConfigSummary | null;
  diagnostics: EnvironmentDiagnostic[];
  canExecute: boolean;
}
