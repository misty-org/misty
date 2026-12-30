export interface AgentScope {
  id: string;
  deviceId: string;
  displayName: string;
  kind: "local_folder";
  relativePath?: string | null;
  available: boolean;
}

export interface AgentDevice {
  id: string;
  displayName: string;
  status: "online" | "offline" | "revoked";
  capabilities: string[];
  lastSeenAt?: string | null;
}

export interface AgentDeviceSnapshot {
  version: 2;
  device: AgentDevice | null;
  scopes: AgentScope[];
  loadedAt: string;
}
