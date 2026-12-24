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

/** The user-present key this computer knows each device by that may control it. */
export function readTrustedDevices(): Promise<Record<string, string>> {
  return invoke("host_trusted_devices");
}

/** Only after the owner compared the check code that the device shows. */
export function trustDevice(device: {
  id: string;
  userPresentJkt: string;
  backgroundJkt: string;
}): Promise<void> {
  return invoke("host_trust_device", { ...device });
}

export function readHostRemoteControlAudit(limit = 100): Promise<RemoteAuditEntry[]> {
  return invoke<RemoteAuditEntry[]>("host_remote_control_audit", { limit });
}
