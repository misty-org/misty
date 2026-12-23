import type { GitBranchCatalog, GitBranchChange } from "@misty/ui";
import type { GitPatchDiff, GitRepoStatus } from "@misty/work/git/repository_types";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { folderOn, parseRemoteFolder, type RemoteFolder } from "@/shared/lib/remote_folder";
import type { ElsewhereCall } from "@/shared/platform/native_invoke";
import { splitPatch } from "./git_patch";
import {
  createProjectAccess,
  resolveProjectTarget,
  type ProjectAccessClient,
  type ProjectGitBlameLine,
  type ProjectGitStatusSnapshot,
  type ProjectSearchOptions,
} from "./project_access";
import { allowSshFolder, RemoteProjectError } from "./remote_project_transport";

type Args = Record<string, unknown>;

interface Call {
  access: ProjectAccessClient;
  /** The project's folder on its computer. */
  root: string;
  /** The item the command names, from the project's folder. */
  relative: string;
  args: Args;
  hostId: string;
  /** A path on that computer as an address, for the pages here. */
  address(path: string): string;
}

const text = (value: unknown) => (typeof value === "string" ? value : "");
const plain = (path: string) => path.replaceAll("\\", "/").replace(/\/+$/, "") || "/";

/** The projects opened so far, since some commands name only a file. */
const roots = new Map<string, Set<string>>();

function rootOf({ hostId, path }: RemoteFolder, args: Args): string {
  const [known] = [args.workspaceRoot, args.gitIgnoreRoot, args.repo].map(text).filter(Boolean);
  if (known) return pathIn(known, hostId);
  const inside = [...(roots.get(hostId) ?? [])]
    .filter((root) => plain(path) === plain(root) || plain(path).startsWith(plain(root) + "/"))
    .sort((a, b) => b.length - a.length);
  return inside[0] ?? path;
}

/** The path in an address of the same computer. */
function pathIn(address: string, hostId: string): string {
  const prefix = folderOn(hostId, "");
  if (!address.startsWith(prefix))
    throw new RemoteProjectError("invalid", "Choose folders on the same computer.");
  return address.slice(prefix.length);
}

function repoStatus(status: ProjectGitStatusSnapshot): GitRepoStatus {
  const { entries } = status;
  return {
    hasRemotes: status.hasRemotes,
    branch: status.branch,
    upstream: status.upstream ?? null,
    ahead: status.ahead,
    behind: status.behind,
    staged: entries
      .filter((entry) => entry.staged)
      .map(({ path, status: xy }) => ({ path, status: xy[0] ?? "M" })),
    unstaged: entries
      .filter((entry) => entry.unstaged || entry.conflicted)
      .map(({ path, status: xy, conflicted }) => ({
        path,
        status: conflicted ? "U" : (xy[1] ?? "M"),
      })),
    untracked: entries.filter((entry) => entry.untracked).map(({ path }) => path),
  };
}

const patchDiff = (refLabel: string, patch: string): GitPatchDiff => ({
  refLabel,
  patch,
  files: splitPatch(patch),
});

const notARepository = (error: unknown) =>
  /not a git repository|isn.t a git/i.test(error instanceof Error ? error.message : String(error));

async function gitInfo({ access, root, address }: Call) {
  const status = await access.gitStatus().catch(async (error) => {
    if (!notARepository(error)) throw error;
    // The folder has to open all the same.
    await access.listDir();
    return null;
  });
  if (!status) return null;
  const worktrees = await access.gitWorktreeList().catch(() => []);
  const here = worktrees.find((tree) => plain(tree.path) === plain(root));
  const top = status.prefix ? root.slice(0, -status.prefix.length) : root;
  return {
    repo_root: address(top),
    repo_name: plain(worktrees.find((tree) => tree.main)?.path ?? top).split("/").pop() ?? "",
    branch: status.branch && status.branch !== "(detached)" ? status.branch : null,
    bare: false,
    linked_worktree: Boolean(here && !here.main),
    ahead: status.upstream ? status.ahead : null,
    behind: status.upstream ? status.behind : null,
  };
}

// What was read of each file, so that a save sends a revision rather than the whole old text.
const read = new Map<string, { text: string; revision: string }>();
const MOST_READ = 200;

function remember(file: string, content: string, revision: string) {
  read.delete(file);
  read.set(file, { text: content, revision });
  if (read.size > MOST_READ) read.delete(read.keys().next().value!);
}

async function readFile({ access, relative, address, root }: Call) {
  const file = await access.readFile(relative);
  if (typeof file.text === "string" && file.revision && !file.truncated)
    remember(address(`${root}/${relative}`), file.text, file.revision);
  if (file.kind !== "text" || !file.truncated) return file;
  // A long table is read one range at a time, all from the same version of the file.
  const { version } = await access.readBytes(relative, 0, 0);
  return { ...file, rangeRevision: version };
}

async function writeFile({ access, relative, args, address, root }: Call) {
  const file = address(`${root}/${relative}`);
  const [expected, content] = [text(args.expected), text(args.content)];
  const known = read.get(file);
  const revision =
    known?.text === expected
      ? await access.saveFile(relative, known.revision, content)
      : await access.writeFile(relative, expected, content);
  remember(file, content, revision);
}

async function readBytes({ access, relative, args }: Call): Promise<ArrayBuffer> {
  const range = args.range as { offset: number; length: number; revision: string } | undefined;
  const parts: Uint8Array[] = [];
  let at = range?.offset ?? 0;
  let end = range ? range.offset + range.length : Infinity;
  let version = range?.revision;
  while (at < end) {
    const part = await access.readBytes(relative, at, range ? end - at : undefined);
    version ??= part.version;
    if (part.version !== version)
      throw new RemoteProjectError("changed", "This file changed while it was read. Try again.");
    if (!range) end = part.size;
    const bytes = Uint8Array.from(atob(part.base64), (char) => char.charCodeAt(0));
    if (!bytes.length) break;
    parts.push(bytes);
    at += bytes.length;
  }
  return new Blob(parts as BlobPart[]).arrayBuffer();
}

const watching = new Map<string, () => void>();

async function watchFile({ access, relative, args }: Call) {
  const id = text(args.watchId);
  watching.get(id)?.();
  if (typeof args.revision !== "string") return "cancelled";
  const stopped = new Promise<"cancelled">((resolve) =>
    watching.set(id, () => resolve("cancelled")),
  );
  try {
    const change = access.waitForChange(relative, args.revision);
    const seen = change.then((changed) => (changed ? "changed" : "timeout"));
    return await Promise.race([seen, stopped]);
  } finally {
    watching.delete(id);
  }
}

type Change =
  | { action: "createFile" | "createFolder"; relative: string }
  | { action: "undoCreate" | "trash" | "duplicate"; relative: string; expected: string }
  | { action: "rename"; relative: string; name: string; expected: string }
  | { action: "restoreTrash" | "redoTrash"; relative: string }
  | {
      action: "move";
      items: { relative: string; expected: string }[];
      destination: string;
    };

const inFolder = (folder: string, name: string) => (folder ? `${folder}/${name}` : name);
const split = (relative: string) => {
  const at = relative.lastIndexOf("/");
  return [relative.slice(0, Math.max(at, 0)), relative.slice(at + 1)] as const;
};

/** Changes files there. Without a receipt to answer with, the pages here offer no undo for them. */
async function changeItems({ access, args }: Call) {
  const change = args.request as Change;
  switch (change.action) {
    case "createFile":
      await access.createFile(change.relative);
      return null;
    case "createFolder":
      await access.createFolder(change.relative);
      return null;
    case "rename":
      await access.renameEntry(
        change.relative,
        inFolder(split(change.relative)[0], change.name),
        change.expected,
      );
      return null;
    case "trash":
      await access.trashEntry(change.relative, change.expected);
      return null;
    case "move": {
      const revisions: null[] = [];
      for (const { relative, expected } of change.items) {
        try {
          const to = inFolder(change.destination, split(relative)[1]);
          await access.renameEntry(relative, to, expected);
          revisions.push(null);
        } catch (error) {
          return { revisions, error: error instanceof Error ? error.message : String(error) };
        }
      }
      return { revisions, error: null };
    }
    default:
      return unavailable();
  }
}

async function switchBranch({ access, args }: Call) {
  const change = args.change as GitBranchChange;
  const now = await access.gitBranches();
  const target =
    change.kind === "new" ? undefined : now.branches.find((branch) => branch.name === change.name);
  if (
    now.current !== change.current ||
    now.head !== change.head ||
    (change.targetOid && target?.oid !== change.targetOid)
  )
    throw new RemoteProjectError("changed", "The branches changed. Open the list again.");
  if (change.kind !== "remote") return access.gitSwitchBranch(change.name, change.kind === "new");
  if (!target) throw new RemoteProjectError("changed", "That branch is gone. Open the list again.");
  await access.gitBranchCreate(target.localName, target.name, true);
}

async function push(access: ProjectAccessClient): Promise<string> {
  const { upstream } = await access.gitStatus();
  const { outcome } = await access.gitPushSafe({ setUpstream: !upstream });
  return outcome ?? "";
}

async function commitAndPush({ access, args }: Call) {
  const said = await access.gitCommit(text(args.message), {
    selection: args.selection as "all" | "staged" | undefined,
    signed: args.signed === true,
  });
  if (args.push)
    await push(access).catch((error) => {
      // The commit is made. The page offers to push again rather than to commit twice.
      throw { pushError: error instanceof Error ? error.message : String(error) };
    });
  return said;
}

async function branches({ access }: Call): Promise<GitBranchCatalog> {
  const { current, upstream, head, branches: all } = await access.gitBranches();
  return { current, upstream, head, branches: all };
}

async function remoteInfo({ access, root, address }: Call) {
  const [remotes, { base }] = await Promise.all([
    access.gitRemotesList(),
    access.gitReview("staged"),
  ]);
  const origin = remotes.find((remote) => remote.name === "origin");
  if (!origin) throw new RemoteProjectError("failed", "This repository has no remote called origin.");
  return { root: address(root), url: origin.fetchUrl, defaultBranch: base };
}

async function worktrees({ access, address }: Call) {
  return (await access.gitWorktreeList()).map((tree) => ({
    path: address(tree.path),
    branch: tree.branch,
    detached: tree.detached,
    bare: tree.bare,
    prunable: false,
    main: tree.main,
  }));
}

async function addWorktree(call: Call) {
  const { access, args, address, hostId } = call;
  const { target } = access;
  const path = pathIn(text(args.path), hostId);
  const branch = text(args.branch);
  const base = text(args.base);
  if (args.newBranch && base) await access.gitBranchCreate(branch, base, false);
  await access.gitWorktreeAdd(path, branch, Boolean(args.newBranch) && !base);
  // The person made this folder just now, over their own sign-in to the server.
  const real = target.kind === "ssh" ? await allowSshFolder(target.remote, path) : path;
  return { path: address(real), branch, detached: false, bare: false, prunable: false, main: false };
}

const blamed = new Map<string, { at: number; lines: Promise<ProjectGitBlameLine[]> }>();
const BLAME_KEPT_MS = 20_000;

async function lineBlame({ access, relative, args, address, root }: Call) {
  const file = address(`${root}/${relative}`);
  let kept = blamed.get(file);
  if (!kept || Date.now() - kept.at > BLAME_KEPT_MS) {
    kept = { at: Date.now(), lines: access.gitFileBlame(relative) };
    kept.lines.catch(() => blamed.delete(file));
    blamed.set(file, kept);
    if (blamed.size > 20) blamed.delete(blamed.keys().next().value!);
  }
  const line = (await kept.lines).find((item) => item.line === args.line);
  if (!line) return null;
  if (/^0+$/.test(line.sha)) return { kind: "modified" };
  return {
    kind: "commit",
    oid: line.sha,
    author: line.author,
    time: line.authorTime,
    summary: line.summary,
    change: null,
  };
}

function unavailable(): never {
  throw new RemoteProjectError(
    "unavailable_there",
    "This isn’t available yet for a project on another computer.",
  );
}

/** What each command for a folder here asks of the computer that has the folder. */
const COMMANDS: Record<string, (call: Call) => Promise<unknown>> = {
  host_git_info: gitInfo,
  host_worktree_list: worktrees,
  host_worktree_add: addWorktree,
  project_list_dir: ({ access, relative }) => access.listDir(relative),
  project_read_file: readFile,
  project_read_bytes: readBytes,
  project_write_file: writeFile,
  project_file_index: ({ access }) => access.indexFiles(),
  project_search_text: ({ access, args }) =>
    access.searchText(text(args.query), args.workspaceOptions as ProjectSearchOptions | undefined),
  project_workspace_file_changed: watchFile,
  project_workspace_mutate: changeItems,
  project_line_blame: lineBlame,
  // Scripts of a repository run only on the computer the person allowed them on.
  project_misty_json_read: async () => null,
  repo_git_status: async ({ access }) => repoStatus(await access.gitStatus()),
  repo_git_branches: branches,
  repo_git_switch_branch: switchBranch,
  repo_git_commits: ({ access, args }) =>
    access.gitCommits({
      limit: (args.limit as number | undefined) ?? 100,
      offset: (args.offset as number | undefined) ?? 0,
      anchor: (args.anchor as string | undefined) ?? null,
    }),
  repo_git_working_diff: async ({ access, args }) => {
    const review = await access.gitReview(text(args.scope) || "all", args.baseRef as string | null);
    return patchDiff(review.label, review.patch);
  },
  repo_git_diff_base: async ({ access, args }) => {
    const review = await access.gitReview("base", args.baseRef as string | null);
    return patchDiff(review.label, review.patch);
  },
  repo_git_commit_diff: async ({ access, args }) =>
    patchDiff(
      text(args.sha),
      await access.gitCommitDiff(text(args.sha), args.parentNumber as number | undefined),
    ),
  repo_git_stage: async ({ access, args }) => {
    await access.gitStage((args.paths as string[]) ?? []);
    return "";
  },
  repo_git_unstage: async ({ access, args }) => {
    await access.gitUnstage((args.paths as string[]) ?? []);
    return "";
  },
  repo_git_discard: ({ access, args }) =>
    access.gitDiscard(text(args.path), args.untracked === true),
  repo_git_pull: ({ access }) => access.gitPull(),
  repo_git_push: ({ access }) => push(access),
  repo_git_commit_and_push: commitAndPush,
  repo_git_remote_info: remoteInfo,
};

/** Does a command on the computer that has the folder, or says that it can't. Never does it here. */
export const runElsewhere: ElsewhereCall = async (command, args, folder) => {
  const run = Object.hasOwn(COMMANDS, command) ? COMMANDS[command] : undefined;
  if (!run) return unavailable();
  const root = rootOf(folder, args);
  const { hostId } = folder;
  const item = plain(parseRemoteFolder(text(args.path))?.path ?? root);
  const relative = item.startsWith(plain(root) + "/") ? item.slice(plain(root).length + 1) : "";
  const target = resolveProjectTarget(hostId, text(args.account) || agentAccountId(), root);
  const answer = await run({
    access: createProjectAccess(target),
    root,
    relative,
    args,
    hostId,
    address: (at) => folderOn(hostId, at),
  });
  // Only a folder that opened can be the root of what is inside it.
  if (command === "host_git_info") {
    const known = roots.get(hostId) ?? new Set();
    roots.set(hostId, known.add(root));
  }
  return answer;
};

