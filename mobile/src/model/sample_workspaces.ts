import type { AppRequests } from "@misty/work/host/app_requests";
import { Refused } from "@misty/work/host/refused";
import type { LocalWorkspaceEntry } from "@misty/work/workspaces/workspace_list";
import type { ListedRepository, Place, PlaceFolder, WorkspaceRequests } from "@misty/work/workspaces/workspace_requests";
import { checkoutName, checkoutTitle, worktreeFolderName } from "@misty/work/workspaces/worktree_names";
import { nextWorkspaceId, workspaceIds } from "./sample_ids";
import { workspaces } from "./sample";
import { checkOut, sampleBranch } from "./sample_repository";

// Invented workspaces that answer like the Misty app does. Delete this file when the real client lands.

/** The list the server keeps, as the computers sent it. */
export const syncedWorkspaces: LocalWorkspaceEntry[] = [
  ...workspaces.map(({ id, name, computerId }, at) => ({ id, name, deviceId: computerId, status: "todo" as const, lastActivityAt: Date.now() - at * 3_600_000 })),
  { id: workspaceIds.blog, name: "blog", deviceId: "mbp", status: "todo", lastActivityAt: 1, archived: true },
];

type Folder = { computer: string; path: string; repository?: boolean };
const folders: Folder[] = [
  { computer: "mbp", path: "Code" },
  ...["storefront", "field-notes", "blog", "playground/todo-app"].map((name) => ({ computer: "mbp", path: `Code/${name}`, repository: true })),
  ...["playground", "playground/sketches", "clients", "clients/harbor"].map((name) => ({ computer: "mbp", path: `Code/${name}` })),
  { computer: "mbp", path: "Brand assets" },
  { computer: "mbp", path: "Brand assets/Logos" },
  { computer: "mini", path: "src" },
  { computer: "mini", path: "src/orders", repository: true },
];

type Checkout = { path: string; branch?: string; main?: boolean; prunable?: boolean; workspace?: string };
type Kept = { computer: string; id: string; name: string; git: boolean; pinned?: boolean; checkouts: Checkout[] };
const repositories: Kept[] = [
  {
    computer: "mbp",
    id: "repo-storefront",
    name: "storefront",
    git: true,
    pinned: true,
    checkouts: [
      { path: "Code/storefront", main: true, workspace: workspaceIds.storefront },
      { path: "Code/feat-currency", workspace: workspaceIds.currency },
      { path: "Code/chore-deps", branch: "chore/deps" },
      { path: "Code/old-search", branch: "old-search", prunable: true },
    ],
  },
  { computer: "mbp", id: "repo-notes", name: "field-notes", git: true, checkouts: [{ path: "Code/field-notes", main: true, branch: "main", workspace: workspaceIds.notes }] },
  { computer: "mini", id: "repo-orders", name: "orders", git: true, checkouts: [{ path: "src/orders", main: true, workspace: workspaceIds.api }] },
];

const entryOf = (id?: string) => syncedWorkspaces.find((item) => item.id === id);
const live = (id?: string) => {
  const entry = entryOf(id);
  return entry && !entry.archived ? entry : undefined;
};
const branchOf = ({ workspace, branch }: Checkout) => (workspace && sampleBranch(workspace)) || branch || "main";
const holds = (workspace: string) => repositories.find((repo) => repo.checkouts.some((item) => item.workspace === workspace));
const nameOf = (path: string) => path.split("/").at(-1) ?? path;
const within = (computer: string, path: string) =>
  folders.filter((item) => item.computer === computer && item.path.startsWith(`${path}/`) && !item.path.slice(path.length + 1).includes("/"));
const pathOf = ({ root, path }: Place) => (path ? `${root}/${path}` : root);

function open(computer: string, name: string) {
  const id = nextWorkspaceId(syncedWorkspaces.length);
  syncedWorkspaces.unshift({ id, name, deviceId: computer, status: "todo", lastActivityAt: Date.now() });
  return { id, name };
}
function add(computer: string, path: string) {
  const folder = folders.find((item) => item.computer === computer && item.path === path);
  if (!folder) throw new Refused("That folder isn’t linked on that computer anymore.");
  const known = repositories.find((repo) => repo.computer === computer && repo.checkouts.some((item) => item.path === path));
  const entry = entryOf(known?.checkouts.find((item) => item.path === path)?.workspace);
  if (entry) {
    entry.archived = false;
    return { workspace: { id: entry.id, name: entry.name } };
  }
  const workspace = open(computer, nameOf(path));
  if (folder.repository) checkOut(workspace.id, "main");
  repositories.push({ computer, id: `repo-${workspace.id}`, name: workspace.name, git: Boolean(folder.repository), checkouts: [{ path, main: true, workspace: workspace.id }] });
  return { workspace };
}

const setup = { file: "misty.json", sha256: "4f2a".repeat(16), command: "npm install && npm run db:seed" };
let allowed = false;

export const workspaceSamples: {
  [Op in keyof WorkspaceRequests]: (args: AppRequests[Op]["args"], computer: string) => AppRequests[Op]["answer"] | Promise<AppRequests[Op]["answer"]>;
} = {
  "workspaces.list": (_, computer) => {
    const mine = repositories.filter((repo) => repo.computer === computer);
    const held = new Set(mine.flatMap((repo) => repo.checkouts.map((item) => item.workspace)));
    return {
      repositories: mine.map((repo): ListedRepository => {
        const main = live(repo.checkouts.find((item) => item.main)?.workspace);
        return {
          id: repo.id,
          name: main?.name ?? repo.name,
          git: repo.git,
          pinned: repo.pinned,
          workspace: main?.id,
          checkouts: repo.git
            ? repo.checkouts.map((item) => ({
                id: item.path,
                name: checkoutName(repo.name, branchOf(item), live(item.workspace)?.name),
                branch: branchOf(item),
                main: item.main,
                prunable: item.prunable,
                workspace: live(item.workspace)?.id,
              }))
            : [],
        };
      }),
      others: syncedWorkspaces.filter((item) => item.deviceId === computer && !item.archived && !held.has(item.id)).map(({ id, name }) => ({ id, name, linked: true })),
      removed: syncedWorkspaces.filter((item) => item.deviceId === computer && item.archived).map(({ id, name }) => ({ id, name })),
    };
  },
  "workspaces.folders": ({ place }, computer) => {
    const found = place ? within(computer, pathOf(place)) : folders.filter((item) => item.computer === computer && !item.path.includes("/"));
    return {
      folders: found.map(({ path, repository }): PlaceFolder => {
        const [root = "", ...rest] = path.split("/");
        return { root, path: rest.join("/"), name: nameOf(path), repository };
      }),
    };
  },
  "workspaces.add": (args, computer) => {
    if ("place" in args) return add(computer, pathOf(args.place));
    for (const repo of repositories) {
      const checkout = repo.checkouts.find((item) => item.path === args.checkout || (item.main && repo.id === args.checkout));
      if (!checkout || repo.computer !== computer) continue;
      const branch = branchOf(checkout);
      const workspace = open(computer, checkout.main ? repo.name : checkoutTitle(repo.name, branch));
      if (repo.git) checkOut(workspace.id, branch, repo.checkouts[0]?.workspace);
      checkout.workspace = workspace.id;
      return { workspace };
    }
    throw new Refused("That checkout isn’t on that computer anymore.");
  },
  "workspaces.clone": async ({ url, place }, computer) => {
    await new Promise((done) => setTimeout(done, 1800));
    const name = /([^/:]+?)(?:\.git)?\/?$/.exec(url.trim())?.[1];
    if (!name || !/^(https:\/\/|git@|ssh:\/\/)/.test(url.trim())) throw new Refused("That isn't a repository address Misty can use.");
    const path = `${pathOf(place)}/${name}`;
    if (folders.some((item) => item.computer === computer && item.path === path)) throw new Refused(`${name} is already there. Pick another folder.`);
    folders.push({ computer, path, repository: true });
    return add(computer, path);
  },
  "workspaces.worktree.defaults": ({ workspace }) => ({ prefix: holds(workspace)?.computer === "mbp" ? "sam/" : "", startFromRemote: false, beside: holds(workspace)?.computer === "mbp" }),
  "workspaces.worktree": ({ workspace, branch, place }, computer) => {
    const repo = holds(workspace);
    const main = repo?.checkouts.find((item) => item.main);
    if (!repo || !main) throw new Refused("This workspace’s folder isn’t a Git repository.");
    const parent = place ? pathOf(place) : main.path.split("/").slice(0, -1).join("/");
    const path = `${parent}/${worktreeFolderName(branch)}`;
    if (folders.some((item) => item.path === path)) throw new Refused("That folder already exists.");
    folders.push({ computer, path, repository: true });
    const made = open(computer, branch.replace(/^origin\//, ""));
    checkOut(made.id, branch, main.workspace);
    repo.checkouts.push({ path, workspace: made.id });
    return { workspace: made, ...(repo.id === "repo-storefront" && !allowed ? { setup } : {}) };
  },
  "workspaces.setup": async () => {
    await new Promise((done) => setTimeout(done, 1500));
    allowed = true;
    return {};
  },
  "workspaces.change": ({ workspace, change }) => {
    const entry = entryOf(workspace);
    if (!entry) throw new Refused("That computer doesn’t have this workspace anymore.");
    const repo = repositories.find((item) => item.checkouts.some((each) => each.main && each.workspace === workspace));
    if ("name" in change) entry.name = change.name;
    if ("pinned" in change && repo) repo.pinned = change.pinned;
    if ("archived" in change && !change.archived) entry.archived = false;
    if (("archived" in change && change.archived) || "deleted" in change) {
      const gone = repo ? repo.checkouts.flatMap((item) => item.workspace ?? []) : [workspace];
      if (repo) repositories.splice(repositories.indexOf(repo), 1);
      for (const id of gone) {
        const each = entryOf(id);
        if (!each) continue;
        if ("deleted" in change) syncedWorkspaces.splice(syncedWorkspaces.indexOf(each), 1);
        else each.archived = true;
      }
    }
    return {};
  },
};
