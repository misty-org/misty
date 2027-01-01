// Asks a computer for things its host does, such as running an agent. A paired computer is reached through
// Misty's server and an SSH server through its own connection. Both answer the same requests.
import { listen } from "@tauri-apps/api/event";
import {
  createHostConnection,
  type HostConnection,
  type HostStreamHandlers,
} from "@misty/agent-kit/host/hostConnection";
import type { HostStreamHandle } from "@misty/agent-kit/host/hostTypes";
import { openHostStream, sendHostRequest, useRemoteDevicesStore } from "@features/account";
import { invoke } from "@api/native/invoke";
import { parseHostId } from "@misty/core/project/remoteFolder";
import {
  deviceError,
  isOfflineError,
  RemoteHostOfflineError,
  RemoteProjectError,
} from "@misty/core/project/remoteProjectError";
import {
  connectSsh,
  deviceLabel,
  onHostBack,
  sendPartsWith,
  splitPayloadChunks,
  sshProblem,
  useSshHealthStore,
} from "./remoteProjectTransport";

const TRIES_WHEN_BUSY = 6;
/** A computer can be away too briefly to be noticed, so it is asked again now and then as well. */
const LOOK_AGAIN_MS = 60_000;

const sshConnections = new Map<string, HostConnection>();
let listening: Promise<unknown> | undefined;

/** Frames can come before a request returns, so this listens before anything is sent. */
function listenToSsh(): Promise<unknown> {
  listening ??= Promise.all([
    listen<{ remote: string; frame: string | null }>("misty://project-ssh-frame", ({ payload }) => {
      const connection = sshConnections.get(payload.remote);
      if (!connection) return;
      // Some of what came was lost, so everything that was followed starts again.
      if (payload.frame === null) return connection.disconnect("disconnected");
      try {
        connection.receive(JSON.parse(payload.frame) as Record<string, unknown>);
      } catch {
        connection.disconnect("disconnected");
      }
    }),
    listen<{ remote: string; online: boolean }>("misty://project-ssh-connection", ({ payload }) => {
      if (!payload.online) sshConnections.get(payload.remote)?.disconnect("disconnected");
    }),
  ]).catch((error: unknown) => {
    listening = undefined;
    throw error;
  });
  return listening;
}

/** The app starts a failure with its code. The connection uses the codes of a paired computer. */
function sendFailure(error: unknown) {
  const words = error instanceof Error ? error.message : String(error);
  const [, code = "failed", message = words] = /^([a-z_]{3,40}): (.*)$/s.exec(words) ?? [];
  return { code: code === "ssh_offline" ? "unavailable" : code, message };
}

function sshConnection(remote: string): HostConnection {
  const known = sshConnections.get(remote);
  if (known) return known;
  const connection = createHostConnection({
    send: (message) => {
      const frame = JSON.stringify({ from_device_id: "", ...message });
      invoke<void>("project_ssh_send", { remote, frame }).catch((error: unknown) =>
        connection.receive({
          type: "host.answer",
          request_id: message.request_id,
          ok: false,
          error: sendFailure(error),
        }),
      );
      return true;
    },
    // Whoever signs in over SSH is the owner there, so there is nothing else to prove.
    sign: async () => {
      await listenToSsh();
      return "";
    },
  });
  sshConnections.set(remote, connection);
  return connection;
}

const codeOf = (error: unknown) => (error as { code?: unknown } | null)?.code;

const known = (hostId: string) => {
  const host = parseHostId(hostId);
  if (!host) throw new Error("Choose a computer.");
  return host;
};

/** What a host is called in the app. */
export function hostLabel(hostId: string): string {
  const host = parseHostId(hostId);
  if (!host) return "This computer";
  return host.kind === "ssh" ? host.name : deviceLabel(host.name);
}

function hostError(hostId: string, error: unknown) {
  const { kind, name } = known(hostId);
  if (kind === "device") return deviceError(deviceLabel(name), error);
  const code = codeOf(error);
  if (typeof code !== "string") return sshProblem(name, error);
  const words = error instanceof Error ? error.message : "";
  if (code === "unsupported" || code === "remote_control_off") return deviceError(name, error);
  return sshProblem(name, `${code === "unavailable" ? "ssh_offline" : code}: ${words}`);
}

/** Asks one computer, and only that one. */
export async function askHost<T>(
  hostId: string,
  op: string,
  args: Record<string, unknown>,
): Promise<T> {
  const { kind, name } = known(hostId);
  for (let tries = 1; ; tries++) {
    try {
      return kind === "device"
        ? await sendHostRequest<T>(name, op, args)
        : await sshConnection(name).request<T>(name, op, args);
    } catch (error) {
      if (codeOf(error) !== "rate_limited" || tries === TRIES_WHEN_BUSY)
        throw hostError(hostId, error);
      await new Promise((resolve) => setTimeout(resolve, 150 * 2 ** tries));
    }
  }
}

export async function streamFromHost<TInitial, TEvent>(
  hostId: string,
  op: string,
  args: Record<string, unknown>,
  handlers: HostStreamHandlers<TEvent>,
): Promise<HostStreamHandle<TInitial>> {
  const { kind, name } = known(hostId);
  try {
    return kind === "device"
      ? await openHostStream<TInitial, TEvent>(name, op, args, handlers)
      : await sshConnection(name).stream<TInitial, TEvent>(name, op, args, handlers);
  } catch (error) {
    throw hostError(hostId, error);
  }
}

/** Text as one argument, or sent ahead in parts when it is too long for one request. */
export async function textForHost(hostId: string, name: string, text: string, beside = "") {
  if (splitPayloadChunks(text + beside).length === 1) return { [name]: text };
  const send = (part: Record<string, unknown>) => askHost(hostId, "project.part", part);
  return { [`${name}_transfer`]: await sendPartsWith(send, text) };
}

export interface HostFile {
  name: string;
  mimeType: string;
  dataUrl: string;
}

const MOST_FILES = 10;
const MOST_FILE_BYTES = 10 * 1024 * 1024;
/** That computer holds only so much until the message comes. */
const MOST_TOGETHER_BYTES = 20 * 1024 * 1024;
/** Fits what one transfer may hold, and whole groups of four characters stay together. */
const TRANSFER_CHARS = 4_000_000;

const contentOf = (file: HostFile) => file.dataUrl.slice(file.dataUrl.indexOf(",") + 1);
const bytesOf = (file: HostFile) => Math.floor((contentOf(file).length * 3) / 4);

/** Why files can't go with a message to another computer, if they can't. */
export function filesProblem(files: readonly HostFile[]): string | undefined {
  if (files.length > MOST_FILES) return `A message can have at most ${MOST_FILES} files.`;
  if (files.some((file) => bytesOf(file) > MOST_FILE_BYTES + 2))
    return "A file can have at most 10 MB.";
  if (files.reduce((sum, file) => sum + bytesOf(file), 0) > MOST_TOGETHER_BYTES)
    return "The files of one message can have at most 20 MB together.";
  return undefined;
}

/** Sends files ahead of the message they belong to. It then names them with what this returns. */
export async function filesForHost(hostId: string, files: readonly HostFile[]) {
  const send = (part: Record<string, unknown>) => askHost(hostId, "project.part", part);
  const sent = [];
  for (const file of files) {
    const content = contentOf(file);
    const transfers: string[] = [];
    for (let at = 0; at < content.length; at += TRANSFER_CHARS)
      transfers.push(await sendPartsWith(send, content.slice(at, at + TRANSFER_CHARS)));
    sent.push({ name: file.name.slice(-120), mime: file.mimeType, transfers });
  }
  return sent;
}

/** Whether a request may have arrived although no answer came. */
export const answerIsMissing = (error: unknown) =>
  isOfflineError(error) || codeOf(error) === "no_answer";

/** Throws when a computer isn't there now. */
export async function reachHost(hostId: string): Promise<void> {
  const { kind, name } = known(hostId);
  if (kind === "ssh") {
    await connectSsh(name);
    const health = useSshHealthStore.getState().remotes.get(name);
    if (!health?.online) throw health?.problem ?? new RemoteHostOfflineError(name);
    return;
  }
  const store = useRemoteDevicesStore.getState();
  const devices = store.loaded ? store.devices : await store.load();
  const device = devices.find((item) => item.id === name);
  if (!device && useRemoteDevicesStore.getState().loaded)
    throw new RemoteProjectError("removed", "That computer is no longer in your account.");
  if (!device?.online) throw new RemoteHostOfflineError(deviceLabel(name));
}

/** Waits until a computer is back, or for a while. It ends early with the signal. */
export function untilHostBack(hostId: string, signal: AbortSignal): Promise<void> {
  const { kind, name } = known(hostId);
  return new Promise((resolve) => {
    if (signal.aborted) return resolve();
    const end = () => {
      clearTimeout(timer);
      stop();
      signal.removeEventListener("abort", end);
      resolve();
    };
    const stop = onHostBack((back) => {
      if (back === hostId) end();
    });
    const timer = setTimeout(
      () =>
        void (kind === "ssh" ? connectSsh(name).catch(() => undefined) : Promise.resolve()).then(
          end,
        ),
      kind === "ssh" ? LOOK_AGAIN_MS / 12 : LOOK_AGAIN_MS,
    );
    signal.addEventListener("abort", end, { once: true });
  });
}
