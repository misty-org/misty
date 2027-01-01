import type { ApprovalPolicyMode, DeviceKind } from "@misty/agent-kit/host/hostTypes";

export type {
  ApprovalPolicyMode,
  AuthState,
  DeviceKind,
  HostEnvironmentSummary,
  HostProviderStatus,
} from "@misty/agent-kit/host/hostTypes";

export function normalizeDeviceKind(raw?: string | null): DeviceKind {
  const normalized = (raw ?? "").trim().toLowerCase();
  if (normalized === "remote" || normalized === "paired" || normalized === "ssh") {
    return "remote";
  }
  return "local";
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
