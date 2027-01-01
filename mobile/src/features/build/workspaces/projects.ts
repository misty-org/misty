// Projects on the owner's computers, for what Work reads of them beside its own requests: pull requests, stacks and
// scripts. A project is asked for on the computer that has it, and nowhere else.
import { askApp } from "@misty/agent-kit/host/appRequests";
import { hostTransport } from "@misty/agent-kit/host/hostRequests";
import { createDeviceProjects } from "@misty/agent-kit/host/deviceProjects";
import { createProjectClient, resolveProjectTarget, type ProjectAccessClient } from "@misty/core/project/projectAccess";
import { folderOn, hostOf } from "@misty/core/project/remoteFolder";
import { RemoteHostOfflineError, RemoteProjectError } from "@misty/core/project/remoteProjectError";
import { useEffect, useState } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "@/state/reason";
import { keptOnPhone } from "@/state/kept";
import { useStore } from "@/state/store";

const computerOf = (id: string) => useStore.getState().computers.find((computer) => computer.id === id);

const deviceProjects = createDeviceProjects({
  request: (...asked) => hostTransport().request(...asked),
  name: (id) => computerOf(id)?.name,
  online: (id) => computerOf(id)?.online,
});

const clients = new Map<string, ProjectAccessClient>();

/** What can be asked about one project, by its address, `device:<id>:/path`. */
export function projectAt(folder: string): ProjectAccessClient {
  let client = clients.get(folder);
  if (!client)
    clients.set(
      folder,
      (client = createProjectClient(resolveProjectTarget(null, "", folder), async (target, request) => {
        if (target.kind !== "device") throw new RemoteProjectError("removed", "This project isn't on one of your computers.");
        return deviceProjects.sendDeviceProjectCall(target.deviceId, target.root, request);
      })),
    );
  return client;
}

/** Whether a project's computer can be asked now. */
export const useProjectOnline = (project: string) =>
  useStore((state) => state.computers.find((computer) => `device:${computer.id}` === hostOf(project))?.online ?? false);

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
