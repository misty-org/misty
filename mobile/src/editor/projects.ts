// Projects on the owner's computers, as the Editor reaches them. A project is asked for on the computer that has it,
// and nowhere else.
import { askApp } from "@misty/work/host/app_requests";
import { hostTransport } from "@misty/work/host/host_requests";
import { createDeviceProjects } from "@misty/work/project/device_projects";
import { createProjectClient, resolveProjectTarget, type ProjectAccessClient, type ProjectCall, type ProjectRequest, type ProjectTarget } from "@misty/work/project/project_access";
import { diskPathOf, folderOn, parseRemoteFolder, serverOf } from "@misty/work/project/remote_folder";
import { RemoteHostOfflineError, RemoteProjectError } from "@misty/work/project/remote_project_error";
import { useEffect, useState } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "@/model/reason";
import { keptOnPhone } from "@/model/kept";
import { requirePresenceStepUp } from "@/model/presence_lock";
import { useStore } from "@/model/store";

const computerOf = (id: string) => useStore.getState().computers.find((computer) => computer.id === id);

export const deviceProjects = createDeviceProjects({
  request: (...asked) => hostTransport().request(...asked),
  stream: (...asked) => hostTransport().stream(...asked),
  name: (id) => computerOf(id)?.name,
  online: (id) => computerOf(id)?.online,
});

/** Whether a request changes what other people get from a remote. Undoing a force push is one more push. */
async function pushes(target: ProjectTarget, request: ProjectRequest) {
  if (request.op === "gitPushSafe" || request.op === "gitTagPush") return true;
  if (request.op !== "gitRecoveryUndo") return false;
  const kept = await call(target, { op: "gitRecoveryList" });
  // One that isn't known here is asked about too.
  const point = kept.kind === "gitRecoveryPoints" ? kept.data.find((item) => item.id === request.id) : undefined;
  return !point || point.action.startsWith("Force push ");
}

const call: ProjectCall = async (target, request) => {
  if (target.kind !== "device") throw new RemoteProjectError("removed", "This project isn't on one of your computers.");
  if (await pushes(target, request)) await requirePresenceStepUp("Confirm pushing commits to the remote repository");
  return deviceProjects.sendDeviceProjectCall(target.deviceId, target.root, request);
};

const clients = new Map<string, ProjectAccessClient>();

/** Everything that can be asked about one project, by its address. */
export function projectAt(folder: string): ProjectAccessClient {
  let client = clients.get(folder);
  if (!client) clients.set(folder, (client = createProjectClient(resolveProjectTarget(null, "", folder), call)));
  return client;
}

/** The computer that a project is asked for on. */
export const computerWith = (folder: string) => parseRemoteFolder(folder)?.name ?? "";

/** Ends once a computer is there again, or with the signal. */
export const computerIsBack = (computerId: string, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    const online = () => Boolean(computerOf(computerId)?.online);
    if (signal.aborted || online()) return resolve();
    const stop = useStore.subscribe(() => online() && done());
    const done = () => {
      stop();
      resolve();
    };
    signal.addEventListener("abort", done, { once: true });
  });

type Folders = { folders: Record<string, string> };

/**
 * Where each workspace's folder is, as its computer said. Lists that the server keeps hold no paths, so the phone
 * remembers it for itself.
 */
const useFolders = create<Folders>()(persist((): Folders => ({ folders: {} }), { name: "workspace_folders", storage: keptOnPhone<Folders>() }));

export const forgetFolders = () => useFolders.setState({ folders: {} });

/** The workspaces whose folder is this project. */
export const workspacesAt = (project: string) =>
  Object.entries(useFolders.getState().folders).flatMap(([workspace, folder]) => (folder === project ? [workspace] : []));

/** A project's workspace, for what is kept by workspace, such as its conversations. */
export function useWorkspaceAt(project: string) {
  const known = useFolders((state) => state.folders);
  return useStore((state) => state.workspaces.find((workspace) => known[workspace.id] === project));
}

/** A project by the names a person knows it by. */
export function useProjectName(project: string) {
  const workspace = useWorkspaceAt(project);
  const computer = useStore((state) => state.computers.find((item) => item.id === computerWith(project)));
  const path = diskPathOf(project);
  const server = serverOf(project);
  const name = workspace?.name ?? path.split(/[\\/]/).filter(Boolean).pop() ?? path;
  return { name, where: [name, server, computer?.name].filter(Boolean).join(" · ") };
}

/** Asks a workspace's computer where its folder is. */
export async function findFolder(workspaceId: string) {
  const workspace = useStore.getState().workspaces.find((item) => item.id === workspaceId);
  if (!workspace) throw new Error("This workspace isn't on any of your computers anymore.");
  const computer = computerOf(workspace.computerId);
  if (!computer?.online) throw new RemoteHostOfflineError(computer?.name ?? "Its computer");
  const { folder } = await askApp(workspace.computerId, "workspace.terminal", { workspace: workspaceId });
  const address = folderOn(`device:${workspace.computerId}`, folder);
  useFolders.setState(({ folders }) => (folders[workspaceId] === address ? {} : { folders: { ...folders, [workspaceId]: address } }));
  return address;
}

/** The address of a workspace's folder. A known one is used at once, and asked for again in case it moved. */
export function useWorkspaceFolder(workspaceId: string) {
  const known = useFolders((state) => state.folders[workspaceId]);
  const online = useStore((state) => {
    const workspace = state.workspaces.find((item) => item.id === workspaceId);
    return state.computers.find((item) => item.id === workspace?.computerId)?.online;
  });
  const [problem, setProblem] = useState<string>();
  const [tries, setTries] = useState(0);
  useEffect(() => {
    let wanted = true;
    setProblem(undefined);
    findFolder(workspaceId).catch((error: unknown) => wanted && setProblem(reasonOf(error)));
    return () => {
      wanted = false;
    };
  }, [online, tries, workspaceId]);
  return { folder: known, problem: known ? undefined : problem, reload: () => setTries((count) => count + 1) };
}
