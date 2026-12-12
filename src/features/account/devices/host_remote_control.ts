import { invoke } from "@tauri-apps/api/core";
import type { RemoteAuditEntry } from "./remote_control";

export function setHostRemoteControl(enabled: boolean): Promise<void> {
  return invoke("host_remote_control_set", { enabled });
}

export function readHostRemoteControlAudit(limit = 100): Promise<RemoteAuditEntry[]> {
  return invoke<RemoteAuditEntry[]>("host_remote_control_audit", { limit });
}
