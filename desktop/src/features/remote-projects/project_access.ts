import {
  createProjectClient,
  type ProjectRequest,
  type ProjectResponse,
  type ProjectTarget,
} from "@misty/work/project/project_access";
import { invoke } from "@/native/invoke";
import { sendDeviceProjectCall, sshProblem } from "./remote_project_transport";

export type * from "@misty/work/project/project_access";
export { resolveProjectTarget } from "@misty/work/project/project_access";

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
