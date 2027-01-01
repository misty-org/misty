import {
  createProjectAccess,
  listDeviceFolders,
  resolveProjectTarget,
  type ProjectTarget,
} from "@features/agents/remote-projects";
import { agentAccountId } from "@features/agents/runEvents";
import { folderOn } from "@misty/core/project/remoteFolder";

/** What makes two addresses the same repository: its server and path, whichever way it is reached. */
export function repositoryKey(address: string): string | undefined {
  const plain = address.trim();
  const [, host, path] =
    /^[a-z][a-z0-9+.-]*:\/\/(?:[^@/]*@)?([^/:]+)(?::\d+)?\/(.+)$/i.exec(plain) ??
    /^(?:[^@/:]+@)?([^/:]+):(?!\/\/)(.+)$/.exec(plain) ??
    [];
  const name = path
    ?.replace(/^\/+|\/+$/g, "")
    .replace(/\.git$/, "")
    .replace(/\/+$/, "");
  return host && name ? `${host.toLowerCase()}/${name}` : undefined;
}

const accessTo = (target: ProjectTarget) => createProjectAccess(target);

async function keysOf(access: ReturnType<typeof accessTo>): Promise<(string | undefined)[]> {
  return (await access.gitRemotesList())
    .filter((remote) => remote.name === "origin")
    .map((remote) => repositoryKey(remote.fetchUrl));
}

/** The folder on another computer that holds the same repository. Fails when none is open there. */
export async function sameProjectThere(checkout: string, deviceId: string): Promise<string> {
  const account = agentAccountId();
  const [key] = await keysOf(accessTo(resolveProjectTarget(null, account, checkout)));
  if (!key)
    throw new Error("This project has no remote called origin, so its branch can’t go along.");
  let trouble: unknown;
  for (const { path } of await listDeviceFolders(deviceId)) {
    try {
      const there = accessTo(resolveProjectTarget(`device:${deviceId}`, account, path));
      if ((await keysOf(there)).includes(key)) return path;
    } catch (cause) {
      trouble = cause;
    }
  }
  throw (
    trouble ?? new Error("This project isn’t open there. Open its folder on that computer first.")
  );
}

/** Opens the chat's pushed branch on the other computer, in a worktree of its own, and answers with its address. */
export async function openBranchThere(input: {
  checkout: string;
  deviceId: string;
  folder: string;
  branch: string;
}): Promise<string> {
  const { checkout, deviceId, folder, branch } = input;
  const account = agentAccountId();
  const hostId = `device:${deviceId}`;
  const { head } = await accessTo(resolveProjectTarget(null, account, checkout)).gitBranches();
  const there = accessTo(resolveProjectTarget(hostId, account, folder));
  const find = async () => (await there.gitWorktreeList()).find((tree) => tree.branch === branch);

  await there.gitFetchBranch(branch);
  let tree = await find();
  if (!tree) {
    // A branch with this name may be there already. What counts is where it stands, which is checked below.
    await there.gitBranchCreate(branch, `refs/remotes/origin/${branch}`, false).catch(() => {});
    await there.gitWorktreeAdd(`.worktrees/${branch.replace(/[^A-Za-z0-9._-]/g, "-")}`, branch);
    tree = await find();
  }
  if (!tree) throw new Error("The chat’s folder couldn’t be made on that computer.");
  if (tree.head !== head)
    throw new Error(
      `The branch ${branch} has other commits on that computer. Bring it up to date there first.`,
    );
  return folderOn(hostId, tree.path);
}
