import { isElsewhere, parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { Refused } from "@misty/agent-kit/host/refused";
import type { StartedOnIssue } from "@misty/core/git/trackerRequests";
import {
  MAX_WORKSPACE_NAME,
  validTrackerRef,
  workspaceIn,
  workspacesIn,
} from "@misty/core/workspaces/workspaceList";
import type { Place, WorkspaceRequests } from "@misty/core/workspaces/workspaceRequests";
import {
  checkoutBranch,
  checkoutName,
  checkoutTitle,
  worktreeFolderName,
} from "@misty/core/workspaces/worktreeNames";
import { spaceWindow } from "@app/windows";
import { getWorktreeDefaults } from "@features/settings";
import { useProjectRepositoryStore } from "@features/spaces";
import { invoke } from "@api/native/invoke";
import {
  addLocalRepository,
  getLocalRepositories,
  updateLocalRepository,
  usualCheckout,
} from "@features/build/repositoryRegistry";
import { trustScriptConfig } from "@features/build/scriptTrust";
import { readWorktreeSetup, runWorktreeSetup } from "@features/build/worktreeSetup";
import {
  addWorktree,
  failureText,
  listWorktrees,
  type WorktreeInfo,
} from "@features/build/worktrees";
import { arrangeWorkspaces, repositoriesIn, workspaceAt } from "@features/build/workspacesHelpers";
import {
  createLocalWorkspace,
  getWorkspaceCatalog,
  moveWorkspacesToSpace,
  updateLocalWorkspace,
  worktreesChanged,
} from "./catalog";
import { folderHandle } from "./handles";
import { listWorkspaceDirectory, workspaceAbsolutePath } from "./files/workspaceFilesHelpers";
import { openWorkspace, type Owner } from "./openWorkspace";
import { shareFolders } from "./sharedFolders";
import { takeOffList } from "./takeOffList";
import {
  bindWorkspaceFolder,
  folderSourceName,
  getWorkspaceFolders,
  lastSegment,
  readWorkspaceFolder,
} from "./workspaceFolder";

const MOST_FOLDERS = 500;
const SERVER_ANSWERS_MS = 5000;

const linkedFolders = (account: string) => invoke<string[]>("space_folders_linked", { account });

/** The folder a place names. It is always one the owner linked here, or inside one. */
async function folderAt(account: string, { root, path }: Place) {
  for (const linked of await linkedFolders(account))
    if ((await folderHandle(linked)) === root)
      return path ? workspaceAbsolutePath({ account, root: linked }, path) : linked;
  throw new Refused("That folder isn’t linked on that computer anymore.");
}

/** A server that takes long to answer doesn't hold up the whole list. */
function soon<T>(folder: string, work: Promise<T>): Promise<T> {
  const server = parseRemoteFolder(folder)?.name;
  if (!server) return work;
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(
      () => reject(new Error(`${server} takes long to answer.`)),
      SERVER_ANSWERS_MS,
    );
    work.then(resolve, reject).finally(() => clearTimeout(timer));
  });
}

/** The repositories and workspaces here, arranged as in this app's sidebar. With a Space, only its own. */
async function arranged({ account, scope }: Owner, space?: string) {
  const folders = getWorkspaceFolders(scope);
  const catalog = getWorkspaceCatalog(scope).items;
  // One on another computer is reached from that computer, never through this one. A server has only this way.
  const items = (space ? workspacesIn(catalog, space) : catalog).filter(
    ({ id }) => !isElsewhere(folders?.[id]),
  );
  const projects = useProjectRepositoryStore.getState().byProjectId;
  const cards = new Map(
    items.map(({ id, projectId }) => [
      id,
      { path: folders?.[id] ?? (projectId ? projects[projectId] : undefined) },
    ]),
  );
  const kept = getLocalRepositories(scope).filter((repo) => !isElsewhere(repo.path));
  const repos = space ? repositoriesIn(kept, catalog, folders, space) : kept;
  const trees = await Promise.all(
    repos.map(async ({ id, path, isGit, hidden }) => {
      if (!isGit || hidden) return { id, worktrees: [] as WorktreeInfo[] };
      try {
        return { id, worktrees: await soon(path, listWorktrees(account, path)) };
      } catch (error) {
        return { id, worktrees: [] as WorktreeInfo[], problem: failureText(error) };
      }
    }),
  );
  return {
    ...arrangeWorkspaces({ repos, trees, items, cards }),
    problems: new Map(trees.map(({ id, problem }) => [id, problem])),
    cards,
    items,
  };
}

/** Opens a folder as a workspace here, or finds the one that has it. One started on an issue is remembered with it. */
async function openFolder(
  { account, scope }: Owner,
  path: string,
  name?: string,
  issue?: StartedOnIssue,
  space: string | null = spaceWindow().spaceId,
) {
  const folder = await readWorkspaceFolder(account, path);
  const known = workspaceAt(
    getWorkspaceCatalog(scope).items.filter((item) => workspaceIn(item, space)),
    getWorkspaceFolders(scope),
    folder.path,
  );
  if (known) {
    if (known.archived) moveWorkspacesToSpace(scope, [known.id], space);
    if (issue && !known.trackerRef)
      updateLocalWorkspace(scope, known.id, { trackerRef: validTrackerRef(issue.trackerRef) });
    return { id: known.id, name: known.name };
  }
  const called = (issue?.name.trim() || name || folderSourceName(folder)).slice(
    0,
    MAX_WORKSPACE_NAME,
  );
  const id = createLocalWorkspace(
    scope,
    { name: called, status: "todo" },
    undefined,
    issue?.trackerRef,
    space,
  );
  bindWorkspaceFolder(scope, id, folder.path);
  // The device that asked opens it next.
  if (parseRemoteFolder(folder.path)) await shareFolders({ account, scope });
  return { id, name: called };
}

/** Adds a folder to the list of repositories, unless it is a worktree of one, and opens it. */
async function addFolder(owner: Owner, path: string, issue?: StartedOnIssue, spaceId?: string) {
  const folder = await readWorkspaceFolder(owner.account, path);
  if (!folder.git?.linked_worktree)
    addLocalRepository(owner.scope, { path: folder.path, isGit: Boolean(folder.git), spaceId });
  return { workspace: await openFolder(owner, folder.path, undefined, issue, spaceId) };
}

/** A workspace's repository: the folder it was cloned to, whichever checkout the workspace opens. */
async function repositoryOf({ account, scope }: Owner, workspace: string) {
  const { folder } = await openWorkspace(scope, account, workspace);
  if (!folder) throw new Refused("This workspace has no folder on that computer.");
  const main = (await listWorktrees(account, folder)).find((tree) => tree.main)?.path ?? folder;
  return { folder, main };
}

const beside = (path: string) => path.replace(/[\\/]+[^\\/]+[\\/]*$/, "");
const isLinked = (account: string, path: string) =>
  readWorkspaceFolder(account, path).then(
    () => true,
    () => false,
  );

/** What the owner's other devices can do with the workspaces here. */
export const workspaceAnswers: {
  [Op in keyof WorkspaceRequests]: (
    owner: Owner,
    args: WorkspaceRequests[Op]["args"],
  ) => Promise<WorkspaceRequests[Op]["answer"]>;
} = {
  "workspaces.list": async (owner, { maintenance, space }) => {
    const { repositories, others, problems, cards, items } = await arranged(owner, space);
    return {
      maintenance: maintenance
        ? await (await import("./deviceMaintenance")).maintenanceReport(owner)
        : undefined,
      repositories: await Promise.all(
        repositories.map(async ({ repo, workspace, checkouts }) => ({
          id: repo.id,
          name: workspace?.name || repo.name,
          git: repo.isGit,
          pinned: repo.pinned,
          workspace: workspace?.id,
          problem: problems.get(repo.id),
          checkouts: await Promise.all(
            checkouts.map(async ({ tree, workspace: opened }) => ({
              id: await folderHandle(tree.path),
              name: checkoutName(repo.name, checkoutBranch(tree), opened?.name),
              branch: checkoutBranch(tree),
              main: tree.main,
              prunable: tree.prunable,
              bare: tree.bare,
              workspace: opened?.id,
            })),
          ),
        })),
      ),
      others: others.map(({ id, name }) => ({ id, name, linked: Boolean(cards.get(id)?.path) })),
      removed: items
        .filter((item) => item.archived && cards.get(item.id)?.path)
        .map(({ id, name, leftSpace }) => ({
          id,
          name: leftSpace ? `${name}, from ${leftSpace}` : name,
        })),
    };
  },
  "workspaces.folders": async ({ account }, { place }) => {
    if (!place) {
      const linked = await linkedFolders(account);
      const names = linked.map(lastSegment);
      /** Folders of the same name are told apart by the one that holds them. */
      const nameOf = (path: string) => {
        const name = lastSegment(path);
        const holder = lastSegment(path.replace(/[\\/]+$/, "").slice(0, -name.length));
        return names.filter((other) => other === name).length > 1 && holder
          ? `${holder}/${name}`
          : name;
      };
      return {
        folders: await Promise.all(
          linked.map(async (path) => {
            const folder = await readWorkspaceFolder(account, path).catch(() => null);
            const repository = Boolean(folder?.git);
            return {
              root: await folderHandle(path),
              path: "",
              name: nameOf(path),
              repository,
            };
          }),
        ),
      };
    }
    const root = await folderAt(account, place);
    const [entries, found] = await Promise.all([
      listWorkspaceDirectory({ account, root }, ""),
      invoke<{ relativePath: string }[]>("repository_discover_repos", { root }).catch(() => []),
    ]);
    const repositories = new Set(found.map((item) => item.relativePath));
    return {
      folders: entries
        .filter((entry) => entry.isDir && !entry.name.startsWith(".") && !entry.ignored)
        .slice(0, MOST_FOLDERS)
        .map(({ name }) => ({
          root: place.root,
          path: place.path ? `${place.path}/${name}` : name,
          name,
          repository: repositories.has(name),
        })),
    };
  },
  "workspaces.add": async (owner, args) => {
    if ("place" in args)
      return addFolder(owner, await folderAt(owner.account, args.place), args.issue, args.space);
    const { repositories } = await arranged(owner, args.space);
    for (const { repo, checkouts } of repositories) {
      for (const { tree } of checkouts) {
        if ((await folderHandle(tree.path)) !== args.checkout) continue;
        const name = tree.main ? repo.name : checkoutTitle(repo.name, checkoutBranch(tree));
        return { workspace: await openFolder(owner, tree.path, name, undefined, args.space) };
      }
      if ((await folderHandle(repo.path)) === args.checkout || repo.id === args.checkout)
        return {
          workspace: await openFolder(owner, repo.path, repo.name, undefined, args.space),
        };
    }
    throw new Refused("That checkout isn’t on that computer anymore.");
  },
  "workspaces.clone": async (owner, { url, place, issue, space }) => {
    const parent = await folderAt(owner.account, place);
    const made = await invoke<{ path: string } | null>("repository_clone", {
      account: owner.account,
      url,
      parent,
    });
    if (!made) throw new Refused("That repository wasn’t cloned.");
    return addFolder(owner, made.path, issue, space);
  },
  "workspaces.worktree.defaults": async (owner, { workspace }) => {
    const { main } = await repositoryOf(owner, workspace);
    const { branchPrefix, startFromRemote } = getWorktreeDefaults();
    return {
      prefix: branchPrefix ? `${branchPrefix}/` : "",
      startFromRemote,
      beside: await isLinked(owner.account, beside(main)),
      usual: getLocalRepositories(owner.scope).some(
        (repo) => repo.path === main && usualCheckout(repo) === "worktree",
      ),
    };
  },
  "workspaces.worktree": async (owner, { workspace, branch, existing, base, place, issue }) => {
    const { account, scope } = owner;
    const { folder, main } = await repositoryOf(owner, workspace);
    const parent = place ? await folderAt(account, place) : beside(main);
    const made = await addWorktree(account, folder, parent, branch, {
      newBranch: !existing,
      directory: worktreeFolderName(branch),
      base,
    });
    worktreesChanged.run(scope);
    const from = getWorkspaceCatalog(scope).items.find((item) => item.id === workspace);
    const opened = {
      workspace: await openFolder(owner, made.path, undefined, issue, from?.spaceId),
    };
    const setup = await readWorktreeSetup(scope, main);
    if (!setup) return opened;
    const { file, sha256, command, trusted } = setup;
    if (!trusted) return { ...opened, setup: { file, sha256, command } };
    return runWorktreeSetup(main, made.path).then(
      () => opened,
      (error: unknown) => ({ ...opened, setupProblem: failureText(error) }),
    );
  },
  "workspaces.setup": async (owner, { workspace, sha256 }) => {
    const { folder, main } = await repositoryOf(owner, workspace);
    const setup = await readWorktreeSetup(owner.scope, main);
    if (setup?.sha256 !== sha256)
      throw new Refused("The setup script changed since you read it. Look at it again.");
    if (folder === main) throw new Refused("Setup only runs in a worktree.");
    await trustScriptConfig(owner.scope, main, setup.file, sha256);
    await runWorktreeSetup(main, folder);
    return {};
  },
  "workspaces.change": async (owner, { workspace, change }) => {
    const { scope } = owner;
    if ("cleanUp" in change)
      return {
        cleaned: await (await import("./deviceMaintenance")).cleanUp(owner, change.cleanUp),
      };
    const entry = getWorkspaceCatalog(scope).items.find((item) => item.id === workspace);
    if (!entry) throw new Refused("That computer doesn’t have this workspace anymore.");
    if ("space" in change) {
      const path = getWorkspaceFolders(scope)?.[workspace];
      moveWorkspacesToSpace(scope, [workspace], change.space);
      if (path && getLocalRepositories(scope).some((repo) => repo.path === path))
        addLocalRepository(scope, { path, spaceId: change.space });
      return {};
    }
    if ("name" in change) {
      const name = change.name.trim().slice(0, MAX_WORKSPACE_NAME);
      if (!name) throw new Refused("Give the workspace a name.");
      updateLocalWorkspace(scope, workspace, { name, lastActivityAt: Date.now() });
      return {};
    }
    if ("archived" in change && !change.archived) {
      const path = getWorkspaceFolders(scope)?.[workspace];
      if (path) await addFolder(owner, path, undefined, entry.spaceId);
      else updateLocalWorkspace(scope, workspace, { archived: false });
      return {};
    }
    const found = (await arranged(owner, entry.spaceId)).repositories.find(
      (item) => item.workspace?.id === workspace,
    );
    if ("pinned" in change) {
      if (!found) throw new Refused("Only a repository can be pinned.");
      updateLocalRepository(scope, found.repo.id, { pinned: change.pinned });
      return {};
    }
    const how = "deleted" in change ? "delete" : "archive";
    const repository = found && { id: found.repo.id, checkouts: found.checkouts };
    if (!takeOffList(scope, how, workspace, repository, entry.spaceId ?? null))
      throw new Refused("Save or discard the edits open in Misty on that computer first.");
    return {};
  },
};
