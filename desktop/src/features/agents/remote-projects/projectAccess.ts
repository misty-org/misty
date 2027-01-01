import {
  createProjectClient,
  type ProjectRequest,
  type ProjectResponse,
  type ProjectTarget,
} from "@misty/core/project/projectAccess";
import { invoke } from "@api/native/invoke";
import { sendDeviceProjectCall, sshProblem } from "./remoteProjectTransport";

export type * from "@misty/core/project/projectAccess";
export { resolveProjectTarget } from "@misty/core/project/projectAccess";

export async function callProjectAccess(
  target: ProjectTarget,
  request: ProjectRequest,
): Promise<ProjectResponse> {
  if (target.kind === "device") {
    return sendDeviceProjectCall(target.deviceId, target.root, request);
  }
  try {
    return await invoke<ProjectResponse>("project_access_call", { target, request });
  } catch (error) {
    throw target.kind === "ssh" ? sshProblem(target.remote, error) : error;
  }
}

/** Single typed access client for local, Misty-host, and SSH projects. */
export const createProjectAccess = (target: ProjectTarget) =>
  createProjectClient(target, callProjectAccess);
