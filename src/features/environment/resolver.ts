import {
  normalizeDeviceKind,
  type ApplyTiming,
  type ApprovalPolicyMode,
  type DeviceReality,
  type EnvironmentDiagnostic,
  type EnvironmentPreset,
  type EnvironmentSource,
  type EnvironmentSpec,
  type ListDelta,
  type ReasoningEffort,
  type RepoScriptConfigSummary,
  type ResolvedEnvironment,
  type ResolvedField,
  type SessionEnvironmentOverride,
  type WorkspaceEnvironmentOverride,
} from "./types";

const APPROVAL_RANK: Record<ApprovalPolicyMode, number> = {
  plan: 0,
  supervised: 1,
  accept_edits: 2,
  auto: 3,
  full_access: 4,
};

export const SYSTEM_ENVIRONMENT_DEFAULTS: Required<
  Pick<
    EnvironmentSpec,
    | "provider"
    | "model"
    | "reasoningEffort"
    | "approvalPolicy"
    | "customInstructions"
    | "workspaceMemoryEnabled"
    | "workspaceMemoryPath"
    | "workspaceMemoryGitTracked"
    | "additionalFolders"
    | "mcpServers"
    | "connectors"
    | "skills"
    | "browserSites"
    | "compactionModel"
    | "completionPolicy"
  >
> = {
  provider: "claude",
  model: "",
  reasoningEffort: "medium",
  approvalPolicy: "supervised",
  customInstructions: "",
  workspaceMemoryEnabled: true,
  workspaceMemoryPath: ".misty/memory",
  workspaceMemoryGitTracked: false,
  additionalFolders: [],
  mcpServers: [],
  connectors: [],
  skills: [],
  browserSites: [],
  compactionModel: "",
  completionPolicy: "human_review",
};

function normalizePath(raw: string): string {
  const trimmed = raw.trim();
  return trimmed.length > 1 ? trimmed.replace(/[\\/]+$/, "") : trimmed;
}

function isPathGranted(
  requestedPath: string,
  granted: DeviceReality["grantedFolders"],
): boolean {
  const target = normalizePath(requestedPath);
  if (!target) return false;
  return granted.some((entry) => {
    const root = normalizePath(entry.path);
    if (!root) return false;
    return target === root || target.startsWith(`${root}/`) || target.startsWith(`${root}\\`);
  });
}

function dedupeStrings(items: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of items) {
    const trimmed = raw.trim();
    if (!trimmed || seen.has(trimmed)) continue;
    seen.add(trimmed);
    out.push(trimmed);
  }
  return out;
}

function applyListLayer(
  base: string[],
  overrideList: string[] | undefined,
  delta: ListDelta | undefined,
): { value: string[]; changed: boolean } {
  let next = [...base];
  let changed = false;
  if (overrideList !== undefined) {
    next = dedupeStrings(overrideList);
    changed = true;
  }
  if (delta?.add?.length) {
    next = dedupeStrings([...next, ...delta.add]);
    changed = true;
  }
  if (delta?.remove?.length) {
    const removeSet = new Set(delta.remove.map((s) => s.trim()));
    next = next.filter((item) => !removeSet.has(item));
    changed = true;
  }
  return { value: next, changed };
}

function resolveScalar<T>(
  defaultValue: T,
  presetValue: T | undefined,
  presetName: string | undefined,
  workspaceValue: T | undefined,
  sessionValue: T | undefined,
  applyTiming: ApplyTiming,
): ResolvedField<T> {
  let value: T = defaultValue;
  let source: EnvironmentSource = "default";
  let inheritedValue: T | undefined;
  let inheritedSource: EnvironmentSource | undefined;

  if (presetValue !== undefined) {
    inheritedValue = value;
    inheritedSource = source;
    value = presetValue;
    source = "preset";
  }
  if (workspaceValue !== undefined) {
    inheritedValue = value;
    inheritedSource = source;
    value = workspaceValue;
    source = "workspace";
  }
  if (sessionValue !== undefined) {
    inheritedValue = value;
    inheritedSource = source;
    value = sessionValue;
    source = "session";
  }

  return {
    value,
    source,
    ...(source === "preset" && presetName ? { presetName } : {}),
    overridden: source === "workspace" || source === "session",
    ...(inheritedValue !== undefined ? { inheritedValue, inheritedSource } : {}),
    applyTiming,
  };
}

function resolveList(
  defaultList: string[],
  presetList: string[] | undefined,
  presetName: string | undefined,
  workspaceList: string[] | undefined,
  workspaceDelta: ListDelta | undefined,
  sessionList: string[] | undefined,
  sessionDelta: ListDelta | undefined,
  applyTiming: ApplyTiming,
): ResolvedField<string[]> {
  let value = dedupeStrings(defaultList);
  let source: EnvironmentSource = "default";
  let inheritedValue: string[] | undefined;
  let inheritedSource: EnvironmentSource | undefined;

  if (presetList !== undefined) {
    inheritedValue = value;
    inheritedSource = source;
    value = dedupeStrings(presetList);
    source = "preset";
  }

  const wsApplied = applyListLayer(value, workspaceList, workspaceDelta);
  if (wsApplied.changed) {
    inheritedValue = value;
    inheritedSource = source;
    value = wsApplied.value;
    source = "workspace";
  }

  const sessApplied = applyListLayer(value, sessionList, sessionDelta);
  if (sessApplied.changed) {
    inheritedValue = value;
    inheritedSource = source;
    value = sessApplied.value;
    source = "session";
  }

  return {
    value,
    source,
    ...(source === "preset" && presetName ? { presetName } : {}),
    overridden: source === "workspace" || source === "session",
    ...(inheritedValue !== undefined ? { inheritedValue, inheritedSource } : {}),
    applyTiming,
  };
}

export interface ResolveEnvironmentInput {
  sessionId: string;
  workspaceId: string;
  checkoutId: string;
  preset?: EnvironmentPreset | null;
  workspaceOverride?: WorkspaceEnvironmentOverride | null;
  sessionOverride?: SessionEnvironmentOverride | null;
  repoScripts?: RepoScriptConfigSummary | null;
  device: DeviceReality;
  systemDefaults?: Partial<typeof SYSTEM_ENVIRONMENT_DEFAULTS>;
}

/**
 * Pure deterministic Environment resolver.
 *
 * Precedence:
 *   System Defaults -> Preset -> Workspace Override -> Repo Config (scripts only) -> Session Override
 *   intersected with Target Device Reality & Host Sandbox.
 *
 * Non-escalation invariant:
 *   Preferences NEVER grant folder access, script trust, browser site access, or exceed
 *   the device's maxApprovalPolicy ceiling. Unmet requirements surface in `diagnostics`.
 */
export function resolveEnvironment(input: ResolveEnvironmentInput): ResolvedEnvironment {
  const defaults = {
    ...SYSTEM_ENVIRONMENT_DEFAULTS,
    ...(input.systemDefaults ?? {}),
  };
  const preset = input.preset ?? null;
  const presetSpec = preset?.spec;
  const presetName = preset?.name;
  const ws = input.workspaceOverride ?? null;
  const sess = input.sessionOverride ?? null;
  const device = input.device;
  const diagnostics: EnvironmentDiagnostic[] = [];

  // 1. Device (thread-level selection, never silent fallback)
  const deviceSource: EnvironmentSource = sess?.deviceId
    ? "session"
    : ws?.spec.preferredDeviceId
      ? "workspace"
      : presetSpec?.preferredDeviceId
        ? "preset"
        : "default";

  const deviceKind = normalizeDeviceKind(device.kind);
  const deviceSandbox = device.sandbox ?? {
    profile: "default",
    approvalPolicy: device.maxApprovalPolicy,
    allowedFolders: device.grantedFolders.map((entry) => entry.path),
  };

  const deviceField: ResolvedEnvironment["device"] = {
    value: {
      deviceId: device.deviceId,
      deviceName: device.deviceName,
      kind: deviceKind,
      online: device.online,
      sandbox: deviceSandbox,
    },
    source: deviceSource,
    ...(deviceSource === "preset" && presetName ? { presetName } : {}),
    overridden: deviceSource === "session" || deviceSource === "workspace",
    applyTiming: "new_session",
  };

  if (!device.online) {
    const msg = `Selected device "${device.deviceName}" is offline. Switch devices explicitly or wait for it to reconnect.`;
    deviceField.blockedReason = msg;
    diagnostics.push({
      kind: "device_offline",
      severity: "blocked",
      field: "device",
      message: msg,
      target: device.deviceId,
    });
  }

  if (deviceKind === "remote" && device.cloudVmKeyExpired) {
    const msg = `Remote host "${device.deviceName}" key expired. Reconnect the device or switch devices.`;
    deviceField.blockedReason = msg;
    diagnostics.push({
      kind: "cloud_vm_key_expired",
      severity: "blocked",
      field: "device",
      message: msg,
      target: device.deviceId,
    });
  }

  // 2. Working directory / checkout
  const workingDirectory: ResolvedField<string | null> = {
    value: device.checkoutPath ?? null,
    source: "default",
    overridden: false,
    applyTiming: "new_session",
  };
  if (!device.checkoutPath) {
    const msg = `Checkout "${input.checkoutId}" is not bound to a local folder on "${device.deviceName}".`;
    workingDirectory.blockedReason = msg;
    diagnostics.push({
      kind: "checkout_missing",
      severity: "blocked",
      field: "checkout",
      message: msg,
      target: input.checkoutId,
    });
  }

  // 3. Provider, Model, Reasoning effort
  const provider = resolveScalar<string>(
    defaults.provider,
    presetSpec?.provider,
    presetName,
    ws?.spec.provider,
    sess?.spec.provider,
    "new_session",
  );

  const probeStatus = provider.value
    ? device.providerStatuses?.find(
        (entry) => entry.id.toLowerCase() === provider.value.toLowerCase(),
      )
    : undefined;

  if (probeStatus && !probeStatus.installed) {
    const msg =
      probeStatus.setupHint ||
      `Provider "${provider.value}" is not installed on "${device.deviceName}".`;
    provider.blockedReason = msg;
    diagnostics.push({
      kind: "provider_not_installed",
      severity: "blocked",
      field: "provider",
      message: msg,
      target: provider.value,
    });
  } else if (probeStatus && probeStatus.authState === "expired") {
    const msg =
      probeStatus.setupHint ||
      `Provider "${provider.value}" login expired on "${device.deviceName}". Sign in locally on that host.`;
    provider.blockedReason = msg;
    diagnostics.push({
      kind: "provider_auth_expired",
      severity: "blocked",
      field: "provider",
      message: msg,
      target: provider.value,
    });
  } else if (probeStatus && probeStatus.authState === "signed_out") {
    const msg =
      probeStatus.setupHint ||
      `Provider "${provider.value}" is signed out on "${device.deviceName}". Sign in locally on that host.`;
    provider.blockedReason = msg;
    diagnostics.push({
      kind: "provider_signed_out",
      severity: "blocked",
      field: "provider",
      message: msg,
      target: provider.value,
    });
  } else if (
    provider.value &&
    device.installedProviders.length > 0 &&
    !device.installedProviders.includes(provider.value)
  ) {
    const msg = `Provider "${provider.value}" is not installed on "${device.deviceName}".`;
    provider.blockedReason = msg;
    diagnostics.push({
      kind: "missing_provider",
      severity: "blocked",
      field: "provider",
      message: msg,
      target: provider.value,
    });
  } else if (
    provider.value &&
    device.authenticatedProviders.length > 0 &&
    !device.authenticatedProviders.includes(provider.value)
  ) {
    const msg = `Provider "${provider.value}" has no credentials in "${device.deviceName}"'s OS keychain.`;
    provider.blockedReason = msg;
    diagnostics.push({
      kind: "missing_credential",
      severity: "blocked",
      field: "provider",
      message: msg,
      target: provider.value,
    });
  }

  const model = resolveScalar<string>(
    defaults.model,
    presetSpec?.model,
    presetName,
    ws?.spec.model,
    sess?.spec.model,
    "next_turn",
  );

  const reasoningEffort = resolveScalar<ReasoningEffort>(
    defaults.reasoningEffort,
    presetSpec?.reasoningEffort,
    presetName,
    ws?.spec.reasoningEffort,
    sess?.spec.reasoningEffort,
    "next_turn",
  );

  // 4. Approval policy (capped by device ceiling — non-escalation!)
  const approvalPolicy = resolveScalar<ApprovalPolicyMode>(
    defaults.approvalPolicy,
    presetSpec?.approvalPolicy,
    presetName,
    ws?.spec.approvalPolicy,
    sess?.spec.approvalPolicy,
    "immediate",
  );

  if (APPROVAL_RANK[approvalPolicy.value] > APPROVAL_RANK[device.maxApprovalPolicy]) {
    const requested = approvalPolicy.value;
    approvalPolicy.value = device.maxApprovalPolicy;
    const msg = `Requested approval policy "${requested}" exceeds "${device.deviceName}"'s ceiling ("${device.maxApprovalPolicy}"); capped automatically.`;
    approvalPolicy.blockedReason = msg;
    diagnostics.push({
      kind: "policy_capped_by_device",
      severity: "warning",
      field: "approvalPolicy",
      message: msg,
      target: requested,
    });
  }

  // 5. Instructions & Workspace Memory
  const customInstructions = resolveScalar<string>(
    defaults.customInstructions,
    presetSpec?.customInstructions,
    presetName,
    ws?.spec.customInstructions,
    sess?.spec.customInstructions,
    "next_turn",
  );

  const workspaceMemoryEnabled = resolveScalar<boolean>(
    defaults.workspaceMemoryEnabled,
    presetSpec?.workspaceMemoryEnabled,
    presetName,
    ws?.spec.workspaceMemoryEnabled,
    sess?.spec.workspaceMemoryEnabled,
    "next_turn",
  );

  const workspaceMemoryPath = resolveScalar<string>(
    defaults.workspaceMemoryPath,
    presetSpec?.workspaceMemoryPath,
    presetName,
    ws?.spec.workspaceMemoryPath,
    sess?.spec.workspaceMemoryPath,
    "next_turn",
  );

  const workspaceMemoryGitTracked = resolveScalar<boolean>(
    defaults.workspaceMemoryGitTracked,
    presetSpec?.workspaceMemoryGitTracked,
    presetName,
    ws?.spec.workspaceMemoryGitTracked,
    sess?.spec.workspaceMemoryGitTracked,
    "immediate",
  );

  // 6. Additional folders (non-escalation: ungranted folders stay pending!)
  const additionalFolders = resolveList(
    defaults.additionalFolders,
    presetSpec?.additionalFolders,
    presetName,
    ws?.spec.additionalFolders,
    ws?.listDeltas?.additionalFolders,
    sess?.spec.additionalFolders,
    sess?.listDeltas?.additionalFolders,
    "immediate",
  );

  const grantedAdditionalFolders: string[] = [];
  const pendingAdditionalFolders: string[] = [];
  for (const folder of additionalFolders.value) {
    if (isPathGranted(folder, device.grantedFolders)) {
      grantedAdditionalFolders.push(folder);
    } else {
      pendingAdditionalFolders.push(folder);
      diagnostics.push({
        kind: "missing_folder_grant",
        severity: "warning",
        field: "additionalFolders",
        message: `Additional folder "${folder}" is requested by Environment preferences but not granted on "${device.deviceName}".`,
        target: folder,
      });
    }
  }
  if (pendingAdditionalFolders.length > 0) {
    additionalFolders.blockedReason = `${pendingAdditionalFolders.length} folder(s) require explicit host grant on ${device.deviceName}.`;
  }

  // 7. Connectors, MCP servers, Skills, Browser sites
  const mcpServers = resolveList(
    defaults.mcpServers,
    presetSpec?.mcpServers,
    presetName,
    ws?.spec.mcpServers,
    ws?.listDeltas?.mcpServers,
    sess?.spec.mcpServers,
    sess?.listDeltas?.mcpServers,
    "new_session",
  );
  for (const server of mcpServers.value) {
    if (!device.installedMcpServers.includes(server)) {
      diagnostics.push({
        kind: "missing_mcp",
        severity: "warning",
        field: "mcpServers",
        message: `MCP server "${server}" is not installed on "${device.deviceName}".`,
        target: server,
      });
    }
  }

  const connectors = resolveList(
    defaults.connectors,
    presetSpec?.connectors,
    presetName,
    ws?.spec.connectors,
    ws?.listDeltas?.connectors,
    sess?.spec.connectors,
    sess?.listDeltas?.connectors,
    "next_turn",
  );
  for (const conn of connectors.value) {
    if (!device.authenticatedConnectors.includes(conn)) {
      diagnostics.push({
        kind: "missing_connector",
        severity: "warning",
        field: "connectors",
        message: `Connector "${conn}" is not authenticated on "${device.deviceName}".`,
        target: conn,
      });
    }
  }

  const skills = resolveList(
    defaults.skills,
    presetSpec?.skills,
    presetName,
    ws?.spec.skills,
    ws?.listDeltas?.skills,
    sess?.spec.skills,
    sess?.listDeltas?.skills,
    "next_turn",
  );

  const browserSites = resolveList(
    defaults.browserSites,
    presetSpec?.browserSites,
    presetName,
    ws?.spec.browserSites,
    ws?.listDeltas?.browserSites,
    sess?.spec.browserSites,
    sess?.listDeltas?.browserSites,
    "immediate",
  );
  const approvedBrowserSites: string[] = [];
  const pendingBrowserSites: string[] = [];
  for (const site of browserSites.value) {
    if (device.approvedBrowserSites.includes(site)) {
      approvedBrowserSites.push(site);
    } else {
      pendingBrowserSites.push(site);
      diagnostics.push({
        kind: "missing_browser_site_grant",
        severity: "warning",
        field: "browserSites",
        message: `Browser site "${site}" requires explicit user approval on "${device.deviceName}".`,
        target: site,
      });
    }
  }

  // 8. Compaction model (defaults to session's active model when empty) & completion policy
  const compactionModel = resolveScalar<string>(
    defaults.compactionModel,
    presetSpec?.compactionModel,
    presetName,
    ws?.spec.compactionModel,
    sess?.spec.compactionModel,
    "next_turn",
  );

  const completionPolicy = resolveScalar<"human_review" | "auto_complete">(
    defaults.completionPolicy,
    presetSpec?.completionPolicy,
    presetName,
    ws?.spec.completionPolicy,
    sess?.spec.completionPolicy,
    "immediate",
  );

  // 9. Repo scripts trust check (non-escalation!)
  const repoScripts = input.repoScripts ?? null;
  if (repoScripts?.sourceFile && repoScripts.trustedOnDevice === false) {
    diagnostics.push({
      kind: "untrusted_script",
      severity: "warning",
      field: "scripts",
      message: `Repository script config "${repoScripts.sourceFile}" is not trusted for its current SHA-256 on "${device.deviceName}".`,
      target: repoScripts.sourceFile,
    });
  }

  const canExecute = !diagnostics.some((d) => d.severity === "blocked");

  return {
    sessionId: input.sessionId,
    workspaceId: input.workspaceId,
    checkoutId: input.checkoutId,
    presetId: preset?.presetId ?? null,
    presetName: preset?.name ?? null,
    device: deviceField,
    workingDirectory,
    isGit: device.isGit,
    branch: device.isGit ? (device.branch ?? null) : null,
    worktreeName: device.isGit ? (device.worktreeName ?? null) : null,
    provider,
    model,
    reasoningEffort,
    approvalPolicy,
    customInstructions,
    workspaceMemoryEnabled,
    workspaceMemoryPath,
    workspaceMemoryGitTracked,
    additionalFolders,
    grantedAdditionalFolders,
    pendingAdditionalFolders,
    mcpServers,
    connectors,
    skills,
    browserSites,
    approvedBrowserSites,
    pendingBrowserSites,
    compactionModel,
    completionPolicy,
    repoScripts,
    diagnostics,
    canExecute,
  };
}
