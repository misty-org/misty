export type ApprovalPolicyMode = "supervised" | "accept_edits" | "auto" | "plan" | "full_access";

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
