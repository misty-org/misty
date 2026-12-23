import type { GitBranchCatalog, GitBranchChange, GitConflictChange } from "@misty/ui";
import type { GitPatchDiff, GitRepoStatus } from "@misty/work/git/repository_types";
import { useUserStore } from "@/features/account/core";
import type { GitCommitChange, GitCommitState } from "@misty/work/git/repository_types";
import { hasWorkspaceFileChanges } from "@/features/app-windows";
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
import type { ProjectItemChange } from "./project_access_changes";
import { FORGE_COMMANDS, forgeArgs } from "./remote_forge_commands";
import { RemoteProjectError } from "./remote_project_transport";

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
const signedIn = () => {
  const { me, accountId } = useUserStore.getState();
  return me?.id || accountId;
};
const plain = (path: string) => path.replaceAll("\\", "/").replace(/\/+$/, "") || "/";

/** The projects opened so far, since some commands name only a file. */
const roots = new Map<string, Set<string>>();

/** What names one item. In a folder that isn't known yet, the item's own folder is the project. */
const ITEM_COMMANDS = new Set([
  "project_read_file",
  "project_read_bytes",
  "project_write_file",
  "project_create_file",
  "project_trash",
  "project_html_preview_open",
]);

function rootOf(command: string, { hostId, path }: RemoteFolder, args: Args): string {
  // A named folder can be a repository of its own inside the project.
  const target = args.target as Args | undefined;
  const [known] = [
    args.workspaceRoot,
    args.gitIgnoreRoot,
    args.repo,
    args.repoRoot,
    args.folder,
    target?.folder,
  ]
    .map(text)
    .filter(Boolean);
  if (known) return pathIn(known, hostId);
  const inside = [...(roots.get(hostId) ?? [])]
    .filter((root) => plain(path) === plain(root) || plain(path).startsWith(plain(root) + "/"))
    .sort((a, b) => b.length - a.length);
  if (inside[0] || !ITEM_COMMANDS.has(command)) return inside[0] ?? path;
  const folder = plain(path).slice(0, plain(path).lastIndexOf("/"));
  return !folder || folder.endsWith(":") ? `${folder}/` : folder;
}

/** An item's path from a folder, or nothing when it isn't in it. */
function within(root: string, item: string): string {
  const top = plain(root).replace(/\/$/, "") + "/";
  return plain(item).startsWith(top) ? plain(item).slice(top.length) : "";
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
    repo_name:
      plain(worktrees.find((tree) => tree.main)?.path ?? top)
        .split("/")
        .pop() ?? "",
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

/** An action on a commit writes files, so typing that isn't saved has to be settled first. */
function settled() {
  if (hasWorkspaceFileChanges())
    throw new RemoteProjectError(
      "dirty",
      "Save editor drafts and commit or stash local changes before applying a commit.",
    );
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
  if (!origin)
    throw new RemoteProjectError("failed", "This repository has no remote called origin.");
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
  const path = pathIn(text(args.path), hostId);
  const branch = text(args.branch);
  const base = text(args.base);
  if (args.newBranch && base) await access.gitBranchCreate(branch, base, false);
  await access.gitWorktreeAdd(path, branch, Boolean(args.newBranch) && !base);
  return {
    path: address(path),
    branch,
    detached: false,
    bare: false,
    prunable: false,
    main: false,
  };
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

async function pasteItem({ access, args, address, root, hostId }: Call) {
  const to = within(root, pathIn(text(args.targetDir), hostId));
  const { path, isDir } = await access.copyItem(pathIn(text(args.source), hostId), to);
  return { path: address(path), isDir };
}

async function onlyHere(): Promise<never> {
  throw new RemoteProjectError(
    "only_here",
    "Apps on this computer can’t open a folder on another computer.",
  );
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
  project_workspace_mutate: ({ access, args }) =>
    access.changeItems(args.request as ProjectItemChange),
  project_line_blame: lineBlame,
  project_create_file: ({ access, relative }) => access.createFile(relative),
  project_trash: ({ access, relative }) => access.trashEntry(relative),
  project_paste: pasteItem,
  project_find_files: async ({ access, args, address, root }) =>
    (await access.findFiles(text(args.query))).map((item) => ({
      ...item,
      path: address(`${root}/${item.relative}`),
    })),
  project_html_preview_open: ({ access, relative }) => access.htmlPreview(relative),
  // That computer keeps which version of the scripts the person allowed there.
  project_misty_json_read: ({ access }) => access.repoScripts(),
  project_misty_json_trust: ({ access, args }) =>
    access.trustRepoScripts(text(args.file), text(args.sha256)),
  project_misty_json_run: ({ access, args }) => access.runRepoScript(text(args.script)),
  project_misty_json_on_worktree_create: ({ access, args, hostId }) =>
    access.setUpWorktree(pathIn(text(args.worktreePath), hostId)),
  project_open_in: onlyHere,
  project_reveal: onlyHere,
  project_reveal_path: onlyHere,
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
  repo_git_conflict: ({ access, args }) => access.gitConflict(text(args.path)),
  repo_git_resolve_conflict: ({ access, args }) =>
    access.gitResolveConflict(
      text(args.path),
      text(args.expected),
      args.resolution as GitConflictChange,
    ),
  repo_git_commit_state: ({ access }) => access.gitCommitState(),
  repo_git_commit_action: async ({ access, args }) => {
    settled();
    return access.gitCommitAction(args.expected as GitCommitState, args.change as GitCommitChange);
  },
};

for (const command of FORGE_COMMANDS)
  COMMANDS[command] = ({ access, args }) => access.forge(command, forgeArgs(args));

/** Does a command on the computer that has the folder, or says that it can't. Never does it here. */
export const runElsewhere: ElsewhereCall = async (command, args, folder) => {
  const run = Object.hasOwn(COMMANDS, command) ? COMMANDS[command] : undefined;
  if (!run) return unavailable();
  const root = rootOf(command, folder, args);
  const { hostId } = folder;
  const item = plain(parseRemoteFolder(text(args.path))?.path ?? root);
  const relative = within(root, item);
  const target = resolveProjectTarget(hostId, text(args.account) || signedIn(), root);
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
