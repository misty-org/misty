import { randomRequestId } from "../host/host_connection";
import type { HostTransport } from "../host/host_requests";
import type { LspEvent, LspInstallResult, LspLanguage, LspServerStatus } from "./editor_lsp_types";
import type { ProjectRequest, ProjectResponse } from "./project_access";
import { serverOf } from "./remote_folder";
import { deviceError, RemoteHostOfflineError, RemoteProjectError } from "./remote_project_error";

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

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(() => resolve(), ms));

/** Sends text of any size ahead of the request that uses it, with whatever reaches that computer. */
export async function sendPartsWith(
  send: (part: Record<string, unknown>) => Promise<unknown>,
  text: string,
): Promise<string> {
  const chunks = splitPayloadChunks(text);
  const transfer_id = randomRequestId();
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

/** A folder the owner lets their other devices open there. */
export interface OpenFolder {
  path: string;
  name: string;
  /** The folders inside it open too. */
  whole: boolean;
}

/** Why code help stopped when its computer went away. */
export const CONNECTION_LOST = "connection_lost";

interface OpenProject {
  streamId: string;
  running: Set<LspLanguage>;
  /** The last thing each language server said about itself. */
  said: Map<LspLanguage, Extract<LspEvent, { kind: "status" }>>;
  close(): void;
}

type LspListener = (targetKey: string, event: LspEvent) => void;

export interface DeviceProjectsPort {
  request: HostTransport["request"];
  stream: HostTransport["stream"];
  /** The computer's name, when this device knows it. */
  name: (deviceId: string) => string | undefined;
  /** Whether it is there now, or `undefined` when nobody has said yet. */
  online: (deviceId: string) => boolean | undefined;
}

/** Projects on the owner's other computers, each reached through a request to that one only. */
export function createDeviceProjects(port: DeviceProjectsPort) {
  const labelOf = (deviceId: string) => port.name(deviceId) || "That computer";

  /** Asks one computer, and only that one. Work that takes long is waited for there. */
  async function ask<T>(
    deviceId: string,
    op: string,
    args: Record<string, unknown>,
    root?: string,
  ): Promise<T> {
    const label = labelOf(deviceId);
    if (port.online(deviceId) === false) throw new RemoteHostOfflineError(label);
    const send = async (name: string, sent: Record<string, unknown>) => {
      for (let tries = 1; ; tries++) {
        try {
          return await port.request<T | { stillWorking: string }>(deviceId, name, sent);
        } catch (error) {
          const failure = deviceError(label, error, serverOf(root));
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

  const sendParts = (deviceId: string, text: string) =>
    sendPartsWith((part) => ask(deviceId, "project.part", part), text);

  /** Does one project request on another of the person's computers. It never moves to another one. */
  async function sendDeviceProjectCall(
    deviceId: string,
    root: string,
    request: ProjectRequest,
  ): Promise<ProjectResponse> {
    const request_json = JSON.stringify(request);
    // The folder takes room in the same request.
    const small = splitPayloadChunks(request_json + root).length === 1;
    const how = small ? { request_json } : { transfer_id: await sendParts(deviceId, request_json) };
    const args = { root, ...how };
    const answer = await ask<{ response: ProjectResponse }>(deviceId, "project.call", args, root);
    return answer.response;
  }

  const listDeviceFolders = async (deviceId: string) =>
    (await ask<{ folders: OpenFolder[] }>(deviceId, "project.folders", {})).folders;

  // Code help on another computer. It pushes what its language servers say.

  const openProjects = new Map<string, Promise<OpenProject>>();
  let lspListener: LspListener | undefined;

  /** Hears what language servers on other computers say. */
  function onDeviceLspEvent(listener: LspListener): void {
    lspListener = listener;
  }

  function openProject(deviceId: string, root: string): Promise<OpenProject> {
    const key = `device:${deviceId}:${root}`;
    const already = openProjects.get(key);
    if (already) return already;
    const running = new Set<LspLanguage>();
    const said: OpenProject["said"] = new Map();
    const opening = port
      .stream<unknown, { event: string; lsp?: LspEvent }>(
        deviceId,
        "project.subscribe",
        { root },
        {
          onData: ({ event, lsp }) => {
            if (event !== "lsp" || !lsp) return;
            if (lsp.kind === "status") said.set(lsp.language, lsp);
            lspListener?.(key, lsp);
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
      )
      .then(
        ({ streamId, close }) => ({ streamId, running, said, close }),
        (error) => {
          if (openProjects.get(key) === opening) openProjects.delete(key);
          throw deviceError(labelOf(deviceId), error, serverOf(root));
        },
      );
    openProjects.set(key, opening);
    return opening;
  }

  async function askLsp<T>(
    deviceId: string,
    root: string,
    what: "status" | "start" | "send" | "stop" | "install",
    language: LspLanguage,
    more: Record<string, unknown> = {},
  ): Promise<T> {
    const { streamId, running, said } = await openProject(deviceId, root);
    if (what === "start") running.add(language);
    const before = said.get(language);
    try {
      const args = { stream_id: streamId, language, ...more };
      const answer = await ask<T>(deviceId, `project.lsp.${what}`, args, root);
      // The stream is quicker than the answer, which may still say what was so before.
      const now = said.get(language);
      return (what === "start" || what === "status") && now && now !== before
        ? { ...answer, state: now.state, detail: now.detail }
        : answer;
    } catch (error) {
      if (what === "start") running.delete(language);
      if (error instanceof RemoteProjectError && error.code === "stream_gone")
        openProjects.delete(`device:${deviceId}:${root}`);
      throw error;
    }
  }

  const sendDeviceLspStatus = (deviceId: string, root: string, language: LspLanguage) =>
    askLsp<LspServerStatus>(deviceId, root, "status", language);

  /** `allow` says the person trusts this project's code to run there. */
  const sendDeviceLspStart = (
    deviceId: string,
    root: string,
    language: LspLanguage,
    allow: boolean,
  ) => askLsp<LspServerStatus>(deviceId, root, "start", language, { allow });

  const sendDeviceLspInstall = (
    deviceId: string,
    root: string,
    language: LspLanguage,
    allow: boolean,
  ) => askLsp<LspInstallResult>(deviceId, root, "install", language, { allow });

  /** Sends messages in order, as many at once as fit. */
  async function sendDeviceLspMessages(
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

  async function sendDeviceLspStop(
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

  return {
    labelOf,
    ask,
    sendDeviceProjectCall,
    listDeviceFolders,
    onDeviceLspEvent,
    sendDeviceLspStatus,
    sendDeviceLspStart,
    sendDeviceLspInstall,
    sendDeviceLspMessages,
    sendDeviceLspStop,
  };
}

export type DeviceProjects = ReturnType<typeof createDeviceProjects>;
