import { useCallback, useEffect } from "react";
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@/native/invoke";
import { openHostStream, sendHostRequest, useRemoteDevicesStore } from "@/features/account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { createDeviceProjects } from "@misty/work/project/device_projects";
import type { ProjectTarget } from "@misty/work/project/project_access";
import {
  deviceError,
  isOfflineError,
  RemoteHostOfflineError,
  RemoteProjectError,
  sshError,
} from "@misty/work/project/remote_project_error";

export { isOfflineError, RemoteHostOfflineError, RemoteProjectError };
export {
  CONNECTION_LOST,
  RELAY_CHUNK_BYTES,
  sendPartsWith,
  splitPayloadChunks,
  type OpenFolder,
} from "@misty/work/project/device_projects";

/** This app's way to projects on the person's other computers. */
export const {
  labelOf: deviceLabel,
  sendDeviceProjectCall,
  listDeviceFolders,
  onDeviceLspEvent,
  sendDeviceLspStatus,
  sendDeviceLspStart,
  sendDeviceLspInstall,
  sendDeviceLspMessages,
  sendDeviceLspStop,
} = createDeviceProjects({
  request: (deviceId, op, args) => sendHostRequest(deviceId, op, args),
  stream: (deviceId, op, args, handlers) => openHostStream(deviceId, op, args, handlers),
  name: (deviceId) => knownDevice(deviceId)?.name,
  online: (deviceId) => knownDevice(deviceId)?.online,
});

function knownDevice(deviceId: string) {
  return useRemoteDevicesStore.getState().devices.find((device) => device.id === deviceId);
}

// SSH servers.

export interface SshHostProbe {
  remote: string;
  target: string;
  reachable: boolean;
  os: string | null;
  arch: string | null;
  hostInstalled: boolean;
  hostRunning: boolean;
  /** Another version of Misty is there. */
  outdated: boolean;
  canInstall: boolean;
  installSummary: string;
  error: string | null;
}

export interface SshHostInstallResult {
  installed: boolean;
  running: boolean;
  message: string;
}

export interface SshHealth {
  online: boolean;
  /** Why the server can't be used, when it isn't just offline. */
  problem?: RemoteProjectError;
  /** What is there, once something was missing. */
  probe?: SshHostProbe;
}

export const useSshHealthStore = create<{ remotes: ReadonlyMap<string, SshHealth> }>(() => ({
  remotes: new Map(),
}));

function setSshHealth(remote: string, next: SshHealth): void {
  useSshHealthStore.setState(({ remotes }) => ({ remotes: new Map(remotes).set(remote, next) }));
}

const NOT_SET_UP = new Set(["host_not_ready", "host_outdated"]);

/** A failed SSH request in plain words. The server counts as offline only when its connection is gone. */
export function sshProblem(remote: string, error: unknown): RemoteProjectError {
  const problem = sshError(remote, error);
  if (isOfflineError(problem)) setSshHealth(remote, { online: false });
  else if (NOT_SET_UP.has(problem.code)) setSshHealth(remote, { online: false, problem });
  return problem;
}

let followingSsh: Promise<unknown> | undefined;
function followSsh(): void {
  followingSsh ??= listen<{ remote: string; online: boolean }>(
    "misty://project-ssh-connection",
    ({ payload: { remote, online } }) => {
      const now = useSshHealthStore.getState().remotes.get(remote);
      if (now?.online !== online) setSshHealth(remote, { online });
    },
  ).catch(() => {
    followingSsh = undefined;
  });
}

const connecting = new Map<string, Promise<void>>();

/** Connects to a server, and looks at what is there when Misty can't be used yet. */
export function connectSsh(remote: string): Promise<void> {
  followSsh();
  const already = connecting.get(remote);
  if (already) return already;
  const work = (async () => {
    try {
      await invoke<void>("project_ssh_connect", { remote });
      setSshHealth(remote, { online: true });
    } catch (error) {
      const problem = sshProblem(remote, error);
      if (isOfflineError(problem)) return;
      const probe = NOT_SET_UP.has(problem.code)
        ? await invoke<SshHostProbe>("project_ssh_probe", { remote }).catch(() => undefined)
        : undefined;
      setSshHealth(remote, { online: false, problem, probe });
    }
  })().finally(() => connecting.delete(remote));
  connecting.set(remote, work);
  return work;
}

/** Sets up or updates Misty on a server. Only after the person agreed. */
export async function installSshProjectHost(remote: string): Promise<SshHostInstallResult> {
  try {
    const result = await invoke<SshHostInstallResult>("project_ssh_install_host", { remote });
    if (result.running) await connectSsh(remote);
    return result;
  } catch (error) {
    throw sshProblem(remote, error);
  }
}

export interface SshFolders {
  path: string;
  parent: string | null;
  git: boolean;
  folders: { name: string; git: boolean }[];
  /** There are more than were listed. */
  more: boolean;
}

/** The folders inside a folder on a server, or inside the person's home folder there. */
export async function listSshFolders(remote: string, folder?: string): Promise<SshFolders> {
  try {
    return await invoke<SshFolders>("project_ssh_folders", { remote, folder: folder ?? null });
  } catch (error) {
    throw sshProblem(remote, error);
  }
}

/** Lets Misty work in one folder on a server. Answers its real path. */
export async function allowSshFolder(remote: string, folder: string): Promise<string> {
  try {
    return await invoke<string>("project_ssh_allow_folder", { remote, folder });
  } catch (error) {
    throw sshProblem(remote, error);
  }
}

// Whether a project's computer is there.

export interface RemoteTargetHealth {
  isRemote: boolean;
  kind: ProjectTarget["kind"];
  label: string;
  online: boolean;
  problem?: RemoteProjectError;
  sshProbe: SshHostProbe | null;
  recheck(): Promise<void>;
}

/** The hosts known to be there now. */
const hostsOnline = () =>
  new Set([
    ...useRemoteDevicesStore
      .getState()
      .devices.filter((device) => device.online && device.remote_control)
      .map((device) => `device:${device.id}`),
    ...[...useSshHealthStore.getState().remotes]
      .filter(([, health]) => health.online)
      .map(([name]) => `ssh:${name}`),
  ]);

/** Hears each host that comes back, by its id. */
export function onHostBack(listener: (hostId: string) => void): () => void {
  let before = hostsOnline();
  const look = () => {
    const now = hostsOnline();
    const back = [...now].filter((host) => !before.has(host));
    before = now;
    back.forEach(listener);
  };
  const stops = [useRemoteDevicesStore.subscribe(look), useSshHealthStore.subscribe(look)];
  return () => stops.forEach((stop) => stop());
}

const FIRST_RETRY_MS = 5_000;
const LONGEST_RETRY_MS = 60_000;

/** Whether a project's computer is there now. A server that went away is tried again by itself. */
export function useRemoteTargetHealth(target?: ProjectTarget): RemoteTargetHealth {
  const deviceId = target?.kind === "device" ? target.deviceId : undefined;
  const remote = target?.kind === "ssh" ? target.remote : undefined;
  const device = useRemoteDevicesStore((state) =>
    deviceId ? state.devices.find((item) => item.id === deviceId) : undefined,
  );
  const devicesLoaded = useRemoteDevicesStore((state) => state.loaded);
  const ssh = useSshHealthStore((state) => (remote ? state.remotes.get(remote) : undefined));

  const recheck = useCallback(async () => {
    if (deviceId) await useRemoteDevicesStore.getState().load();
    if (remote && hasTauriInternals()) await connectSsh(remote);
  }, [deviceId, remote]);

  useEffect(() => {
    if (deviceId && !devicesLoaded) void recheck().catch(() => undefined);
  }, [deviceId, devicesLoaded, recheck]);

  const retrying = Boolean(remote) && (!ssh || (!ssh.online && !ssh.problem));
  useEffect(() => {
    if (!retrying) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const attempt = async (pause: number) => {
      await recheck();
      if (!stopped)
        timer = setTimeout(() => void attempt(Math.min(pause * 2, LONGEST_RETRY_MS)), pause);
    };
    void attempt(FIRST_RETRY_MS);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [recheck, retrying]);

  if (deviceId) {
    // A computer that left the person's account can't come back by itself.
    const online = device ? device.online && device.remote_control === true : !devicesLoaded;
    const problem =
      device?.online && !device.remote_control
        ? deviceError(device.name || "That computer", { code: "remote_control_off" })
        : devicesLoaded && !device
          ? new RemoteProjectError("removed", "This computer is no longer in your account.")
          : undefined;
    const label = device?.name || "That computer";
    return { isRemote: true, kind: "device", label, online, problem, sshProbe: null, recheck };
  }
  if (remote)
    return {
      isRemote: true,
      kind: "ssh",
      label: remote,
      online: ssh?.online ?? true,
      problem: ssh?.problem,
      sshProbe: ssh?.probe ?? null,
      recheck,
    };
  return {
    isRemote: false,
    kind: "local",
    label: "This computer",
    online: true,
    sshProbe: null,
    recheck,
  };
}
