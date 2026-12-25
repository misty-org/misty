import { randomRequestId } from "../host/host_connection";
import type { HostTransport } from "../host/host_requests";
import type { ProjectRequest, ProjectResponse } from "./project_access";
import { serverOf } from "./remote_folder";
import { deviceError, RemoteHostOfflineError } from "./remote_project_error";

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

export interface DeviceProjectsPort {
  request: HostTransport["request"];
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

  return {
    labelOf,
    ask,
    sendDeviceProjectCall,
    listDeviceFolders,
  };
}

export type DeviceProjects = ReturnType<typeof createDeviceProjects>;
