import { invoke } from "@tauri-apps/api/core";
import type { RemoteAuditEntry } from "./remote_control";

export async function readHostRemoteControl(): Promise<boolean> {
  const enabled = await invoke<unknown>("host_remote_control_get");
  if (typeof enabled !== "boolean") throw Error("Couldn’t verify this computer’s access.");
  return enabled;
}

export function setHostRemoteControl(enabled: boolean): Promise<void> {
  return invoke("host_remote_control_set", { enabled });
}

export function readHostRemoteControlAudit(limit = 100): Promise<RemoteAuditEntry[]> {
  return invoke<RemoteAuditEntry[]>("host_remote_control_audit", { limit });
}
