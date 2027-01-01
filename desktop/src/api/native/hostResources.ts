import { invoke } from "@api/native/invoke";

export interface HostResources {
  cpuPercent: number;
  cpuCount: number;
  memoryUsed: number;
  memoryTotal: number;
  disk?: { freeBytes: number; totalBytes: number };
}

/** The host exposes only aggregate data. Older workers omit disk capacity. */
export interface HostProcessUsage {
  pid: number;
  parentPid?: number | null;
  name: string;
  kind: "agent" | "shell" | "vm" | "misty" | "other";
  cpuPercent: number;
  memoryBytes: number;
  stoppable: boolean;
}

export async function readHostProcesses(): Promise<HostProcessUsage[]> {
  return invoke<HostProcessUsage[]>("project_host_processes");
}

export async function stopHostProcess(pid: number, force = false): Promise<void> {
  await invoke<void>("project_host_process_stop", { pid, force });
}

export async function readHostResources(includeDisk = false): Promise<HostResources> {
  const { cpuPercent, cpuCount, memoryTotal, memoryUsed, disk } = await (includeDisk
    ? invoke<HostResources>("project_host_resources", { includeDisk: true })
    : invoke<HostResources>("project_host_resources"));
  if (
    ![cpuPercent, cpuCount, memoryUsed, memoryTotal].every(Number.isFinite) ||
    cpuPercent < 0 ||
    cpuPercent > 100 ||
    !Number.isInteger(cpuCount) ||
    cpuCount <= 0 ||
    memoryTotal <= 0 ||
    memoryUsed < 0 ||
    memoryUsed > memoryTotal
  )
    throw new Error("Invalid host sample");
  const result: HostResources = { cpuPercent, cpuCount, memoryUsed, memoryTotal };
  if (
    includeDisk &&
    disk &&
    Number.isFinite(disk.freeBytes) &&
    Number.isFinite(disk.totalBytes) &&
    disk.totalBytes > 0 &&
    disk.freeBytes >= 0
  ) {
    result.disk = {
      freeBytes: Math.min(disk.freeBytes, disk.totalBytes),
      totalBytes: disk.totalBytes,
    };
  }
  return result;
}
