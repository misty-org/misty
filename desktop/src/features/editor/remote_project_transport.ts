import { useCallback, useEffect } from "react";
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@/native/invoke";
import { openHostStream, sendHostRequest, useRemoteDevicesStore } from "@/features/account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { ProjectRequest, ProjectResponse, ProjectTarget } from "./project_access";
import type { LspEvent, LspInstallResult, LspLanguage, LspServerStatus } from "./editor_lsp_types";
import {
  deviceError,
  isOfflineError,
  RemoteHostOfflineError,
  RemoteProjectError,
  sshError,
} from "./remote_project_error";

export { isOfflineError, RemoteHostOfflineError, RemoteProjectError };

/** The server takes 12 KiB of arguments. This leaves room for the names around the text. */
export const RELAY_CHUNK_BYTES = 10_500;
const PARTS_AT_ONCE = 6;
const TRIES_WHEN_BUSY = 6;

/** The bytes one character takes inside a JSON string, written the longest way either side writes it. */
function sentSize(code: number): number {
  if (code === 0x22 || code === 0x5c) return 2;
  if (code < 0x20 || code === 0x3c || code === 0x3e || code === 0x26) return 6;
  if (code < 0x80) return 1;
  if (code < 0x800) return 2;
  if (code === 0x2028 || code === 0x2029 || (code >= 0xd800 && code <= 0xdfff)) return 6;
  return code > 0xffff ? 4 : 3;
}

/** Splits text into parts that each fit in one request once they are written as JSON. */
export function splitPayloadChunks(payload: string, maxBytes = RELAY_CHUNK_BYTES): string[] {
  const chunks: string[] = [];
  let [start, size, at] = [0, 0, 0];
  while (at < payload.length) {
    const code = payload.codePointAt(at)!;
    const more = sentSize(code);
    if (size + more > maxBytes && at > start) {
      chunks.push(payload.slice(start, at));
      [start, size] = [at, 0];
    }
    size += more;
    at += code > 0xffff ? 2 : 1;
  }
  chunks.push(payload.slice(start));
  return chunks;
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

export function deviceLabel(deviceId: string): string {
  const { devices } = useRemoteDevicesStore.getState();
  return devices.find((device) => device.id === deviceId)?.name || "That computer";
}

/** Asks one computer, and only that one. Work that takes long is waited for there. */
async function ask<T>(deviceId: string, op: string, args: Record<string, unknown>): Promise<T> {
  const label = deviceLabel(deviceId);
  const known = useRemoteDevicesStore.getState().devices.find((device) => device.id === deviceId);
  if (known && !known.online) throw new RemoteHostOfflineError(label);
  const send = async (name: string, sent: Record<string, unknown>) => {
    for (let tries = 1; ; tries++) {
      try {
        return await sendHostRequest<T | { stillWorking: string }>(deviceId, name, sent);
      } catch (error) {
        const failure = deviceError(label, error);
        if (failure.code !== "rate_limited" || tries === TRIES_WHEN_BUSY) throw failure;
        await wait(150 * 2 ** tries);
      }
    }
  };
  let answer = await send(op, args);
  while (answer && typeof answer === "object" && "stillWorking" in answer)
    answer = await send("app.wait", { id: answer.stillWorking });
  return answer as T;
}

/** Sends text of any size ahead of the request that uses it, with whatever reaches that computer. */
export async function sendPartsWith(
  send: (part: Record<string, unknown>) => Promise<unknown>,
  text: string,
): Promise<string> {
  const chunks = splitPayloadChunks(text);
  const transfer_id = crypto.randomUUID();
  let next = 0;
  const work = async () => {
    while (next < chunks.length) {
      const index = next++;
      await send({ transfer_id, index, total: chunks.length, chunk: chunks[index] });
    }
  };
  await Promise.all(Array.from({ length: PARTS_AT_ONCE }, work));
  return transfer_id;
}

const sendParts = (deviceId: string, text: string) =>
  sendPartsWith((part) => ask(deviceId, "project.part", part), text);

/** Does one project request on another of the person's computers. It never moves to another one. */
export async function sendDeviceProjectCall(
  deviceId: string,
  root: string,
  request: ProjectRequest,
): Promise<ProjectResponse> {
  const request_json = JSON.stringify(request);
  // The folder takes room in the same request.
  const small = splitPayloadChunks(request_json + root).length === 1;
  const how = small ? { request_json } : { transfer_id: await sendParts(deviceId, request_json) };
  const answer = await ask<{ response: ProjectResponse }>(deviceId, "project.call", {
    root,
    ...how,
  });
  return answer.response;
}

/** A folder the owner lets their other devices open there. */
export interface OpenFolder {
  path: string;
  name: string;
  /** The folders inside it open too. */
  whole: boolean;
}

export const listDeviceFolders = async (deviceId: string) =>
  (await ask<{ folders: OpenFolder[] }>(deviceId, "project.folders", {})).folders;

// Code help on another computer. It pushes what its language servers say.

interface OpenProject {
  streamId: string;
  running: Set<LspLanguage>;
  close(): void;
}

type LspListener = (targetKey: string, event: LspEvent) => void;

const openProjects = new Map<string, Promise<OpenProject>>();
let lspListener: LspListener | undefined;

/** Hears what language servers on other computers say. */
export function onDeviceLspEvent(listener: LspListener): void {
  lspListener = listener;
}

function openProject(deviceId: string, root: string): Promise<OpenProject> {
  const key = `device:${deviceId}:${root}`;
  const already = openProjects.get(key);
  if (already) return already;
  const running = new Set<LspLanguage>();
  const opening = openHostStream<unknown, { event: string; lsp?: LspEvent }>(
    deviceId,
    "project.subscribe",
    { root },
    {
      onData: ({ event, lsp }) => {
        if (event === "lsp" && lsp) lspListener?.(key, lsp);
      },
      onClose: () => {
        if (openProjects.get(key) === opening) openProjects.delete(key);
        // They end with the stream there, and start again once the computer is back.
        for (const language of running)
          lspListener?.(key, {
            kind: "status",
            root,
            language,
            state: "stopped",
            detail: CONNECTION_LOST,
          });
      },
    },
  ).then(
    ({ streamId, close }) => ({ streamId, running, close }),
    (error) => {
      if (openProjects.get(key) === opening) openProjects.delete(key);
      throw deviceError(deviceLabel(deviceId), error);
    },
  );
  openProjects.set(key, opening);
  return opening;
}

/** Why code help stopped when its computer went away. */
export const CONNECTION_LOST = "connection_lost";

async function askLsp<T>(
  deviceId: string,
  root: string,
  what: "status" | "start" | "send" | "stop" | "install",
  language: LspLanguage,
  more: Record<string, unknown> = {},
): Promise<T> {
  const { streamId, running } = await openProject(deviceId, root);
  if (what === "start") running.add(language);
  try {
    const args = { stream_id: streamId, language, ...more };
    return await ask<T>(deviceId, `project.lsp.${what}`, args);
  } catch (error) {
    if (what === "start") running.delete(language);
    if (error instanceof RemoteProjectError && error.code === "stream_gone")
      openProjects.delete(`device:${deviceId}:${root}`);
    throw error;
  }
}

export const sendDeviceLspStatus = (deviceId: string, root: string, language: LspLanguage) =>
  askLsp<LspServerStatus>(deviceId, root, "status", language);

/** `allow` says the person trusts this project's code to run there. */
export const sendDeviceLspStart = (
  deviceId: string,
  root: string,
  language: LspLanguage,
  allow: boolean,
) => askLsp<LspServerStatus>(deviceId, root, "start", language, { allow });

export const sendDeviceLspInstall = (
  deviceId: string,
  root: string,
  language: LspLanguage,
  allow: boolean,
) => askLsp<LspInstallResult>(deviceId, root, "install", language, { allow });

/** Sends messages in order, as many at once as fit. */
export async function sendDeviceLspMessages(
  deviceId: string,
  root: string,
  language: LspLanguage,
  messages: readonly string[],
): Promise<void> {
  let batch: string[] = [];
  const flush = async () => {
    if (!batch.length) return;
    const sent = batch;
    batch = [];
    await askLsp(deviceId, root, "send", language, { messages: sent });
  };
  for (const message of messages) {
    if (batch.length && splitPayloadChunks([...batch, message].join('","')).length > 1)
      await flush();
    if (splitPayloadChunks(message).length > 1) {
      const transfer_id = await sendParts(deviceId, message);
      await askLsp(deviceId, root, "send", language, { transfer_id });
    } else batch.push(message);
  }
  await flush();
}

export async function sendDeviceLspStop(
  deviceId: string,
  root: string,
  language: LspLanguage,
): Promise<void> {
  const key = `device:${deviceId}:${root}`;
  const opened = await openProjects.get(key);
  if (!opened?.running.delete(language)) return;
  if (opened.running.size) return askLsp(deviceId, root, "stop", language);
  // Its last language server ends with the stream.
  openProjects.delete(key);
  opened.close();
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
