import {
  allowedWorkspaceRef,
  isSimpleBranch,
  worktreeFolderName,
  worktreePrefix,
} from "@misty/work/workspaces/worktree_names";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { invoke } from "@/native/invoke";
import { pathOf } from "@misty/work/project/remote_folder";

export { allowedWorkspaceRef, worktreeFolderName } from "@misty/work/workspaces/worktree_names";

export interface WorktreeInfo {
  path: string;
  branch: string | null;
  detached: boolean;
  bare: boolean;
  prunable: boolean;
  main: boolean;
}

const ADJECTIVES = [
  "amber",
  "bright",
  "calm",
  "clear",
  "crisp",
  "deft",
  "fair",
  "fleet",
  "fresh",
  "keen",
  "light",
  "lively",
  "neat",
  "nimble",
  "quiet",
  "rapid",
  "sharp",
  "steady",
  "swift",
  "warm",
] as const;

const NOUNS = [
  "alder",
  "birch",
  "brook",
  "cedar",
  "cove",
  "crane",
  "finch",
  "grove",
  "harbor",
  "heron",
  "larch",
  "maple",
  "meadow",
  "otter",
  "pine",
  "plover",
  "ridge",
  "river",
  "spruce",
  "wren",
] as const;

export const failureText = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

function worktreePath(parent: string, folder: string) {
  const separator = pathOf(parent).includes("\\") ? "\\" : "/";
  return parent.replace(/[\\/]+$/, "") + separator + folder;
}

// An explicit action creates an isolated checkout in an as-yet absent child directory.
// The native host checks both the repository and destination against this account's links.
export function addWorktree(
  account: string,
  repo: string,
  parent: string,
  branch: string,
  options: { newBranch?: boolean; base?: string; directory?: string } = {},
) {
  const { newBranch = true, base, directory = branch } = options;
  if (
    base &&
    (!newBranch || base.length > 160 || base.split("/").some((segment) => !isSimpleBranch(segment)))
  ) {
    throw new Error("Choose a valid starting branch or commit.");
  }
  if (
    !account ||
    !repo ||
    !parent ||
    !isSimpleBranch(directory) ||
    directory !== worktreeFolderName(branch) ||
    branch.split("/").some((part) => !isSimpleBranch(part))
  ) {
    throw new Error(
      "Choose a valid branch name using letters, numbers, dots, dashes, underscores or slashes.",
    );
  }
  const path = worktreePath(parent, directory);
  return invoke<WorktreeInfo>("host_worktree_add", {
    account,
    repo,
    path,
    branch,
    newBranch,
    base: base || null,
  });
}

/** Creates an isolated worktree directly inside `<repo>/.worktrees/<dir>` (auto-gitignored by the host). */
export function addRepoWorktree(
  account: string,
  repo: string,
  branch: string,
  options: { newBranch?: boolean; base?: string } = {},
) {
  const parent = worktreePath(repo, ".worktrees");
  return addWorktree(account, repo, parent, branch, {
    ...options,
    directory: worktreeFolderName(branch),
  }).catch((error: unknown) => {
    // A project without a commit has nothing a worktree could start from.
    if (
      !options.base &&
      /invalid reference: HEAD|not a valid object name/i.test(failureText(error))
    )
      throw new Error("Make a first commit, then start a new worktree. It begins from a commit.");
    throw error;
  });
}

export function removeWorktree(account: string, path: string, force = false) {
  return invoke<void>("host_worktree_remove", {
    account,
    path,
    force,
  });
}

function randomIndex(length: number): number {
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    const buf = new Uint32Array(1);
    crypto.getRandomValues(buf);
    return buf[0]! % length;
  }
  return Math.floor(Math.random() * length);
}

/** Generates a readable branch slug from an optional prompt, or a clean two-word default. */
export function generateWorktreeSlug(prompt?: string): string {
  if (prompt) {
    const words = prompt
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 40)
      .replace(/-+$/g, "");
    if (words) return words;
  }
  return `${ADJECTIVES[randomIndex(ADJECTIVES.length)]}-${NOUNS[randomIndex(NOUNS.length)]}`;
}

/**
 * Resolves the effective branch prefix for a repository:
 * 1. Explicit per-repository override (takes precedence even when empty)
 * 2. Repository `misty.json` `worktree.branchPrefix`
 * 3. Personal prefix from Hub > Git
 */
export function resolveEffectiveBranchPrefix(sources: {
  repoOverride?: string;
  mistyJsonPrefix?: string | null;
  personalPrefix?: string | null;
}): { prefix: string; source: "repo" | "misty-json" | "personal" | "none" } {
  if (sources.repoOverride !== undefined) {
    const clean = worktreePrefix(sources.repoOverride);
    if (clean !== null) {
      return { prefix: clean, source: "repo" };
    }
  }
  if (typeof sources.mistyJsonPrefix === "string") {
    const clean = worktreePrefix(sources.mistyJsonPrefix);
    if (clean !== null) {
      return { prefix: clean, source: "misty-json" };
    }
  }
  const personal = worktreePrefix(sources.personalPrefix ?? "");
  if (personal) {
    return { prefix: personal, source: "personal" };
  }
  return { prefix: "", source: "none" };
}

/** Combines an optional validated prefix and slug into a Git-safe branch name. */
export function composeWorktreeBranch(prefix: string | null | undefined, slug: string): string {
  const cleanSlug =
    slug
      .toLowerCase()
      .replace(/[^a-z0-9._-]+/g, "-")
      .replace(/^[^a-z0-9_]+/, "")
      .replace(/\.+$/, "")
      .replace(/\.lock$/i, "")
      .replace(/-+$/g, "") || "worktree";
  const cleanPrefix = worktreePrefix(prefix ?? "") ?? "";
  if (!cleanPrefix) return cleanSlug.slice(0, 96).replace(/[-.]+$/, "") || "worktree";
  const room = Math.max(8, 96 - cleanPrefix.length - 1);
  const trimmedSlug = cleanSlug.slice(0, room).replace(/[-.]+$/, "") || "worktree";
  return `${cleanPrefix}/${trimmedSlug}`;
}

/**
 * Builds a clean git branch name from the first prompt of a worktree thread.
 * When `options` is omitted, preserves the legacy `build/<slug>-<suffix>` format;
 * pass `{ prefix }` to use the resolved personal or per-repository branch prefix.
 */
export function branchNameFromPrompt(
  prompt: string,
  options?: { prefix?: string | null; includeRandomSuffix?: boolean },
): string {
  const words = prompt
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 36)
    .replace(/-+$/g, "");
  const slug = words || "thread";
  if (options === undefined) {
    const suffix =
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? crypto.randomUUID().slice(0, 4)
        : Math.random().toString(36).slice(2, 6);
    return `build/${slug}-${suffix}`;
  }
  const base = options.includeRandomSuffix
    ? `${slug}-${
        typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
          ? crypto.randomUUID().slice(0, 4)
          : Math.random().toString(36).slice(2, 6)
      }`
    : words || generateWorktreeSlug();
  return composeWorktreeBranch(options.prefix, base);
}

/** Resolves a branch name against existing branches and worktree folders, appending `-2`, `-3`, ... on collision. */
export function resolveUniqueBranchName(
  desired: string,
  existingBranches: Iterable<string>,
  existingWorktreeDirs: Iterable<string> = [],
): { branch: string; renamed: boolean } {
  const clean = desired.trim();
  if (!clean) return { branch: clean, renamed: false };
  const takenBranches = new Set<string>();
  for (const name of existingBranches) {
    const normalized = name.trim().replace(/^refs\/heads\//, "");
    if (normalized) takenBranches.add(normalized.toLowerCase());
  }
  const takenDirs = new Set<string>();
  for (const dir of existingWorktreeDirs) {
    const normalized = dir.trim();
    if (normalized) takenDirs.add(normalized.toLowerCase());
  }
  const collides = (candidate: string) =>
    takenBranches.has(candidate.toLowerCase()) ||
    takenDirs.has(worktreeFolderName(candidate).toLowerCase());
  if (!collides(clean)) {
    return { branch: clean, renamed: false };
  }
  const maxBaseLength = 94;
  const trimmedBase = clean.slice(0, maxBaseLength).replace(/[-.]+$/, "") || "worktree";
  for (let n = 2; n <= 99; n++) {
    const candidate = `${trimmedBase}-${n}`;
    if (allowedWorkspaceRef(candidate, "existing") && !collides(candidate)) {
      return { branch: candidate, renamed: true };
    }
  }
  const fallbackSuffix = Math.random().toString(36).slice(2, 6);
  return { branch: `${trimmedBase.slice(0, 88)}-${fallbackSuffix}`, renamed: true };
}

export function isBranchCollisionError(error: unknown): boolean {
  const text = failureText(error);
  return /already exists|is already there|already checked out|already used by worktree/i.test(text);
}

export async function readRepoExistingNames(
  account: string,
  repo: string,
): Promise<{ branches: string[]; worktreeDirs: string[] }> {
  const [worktrees, branchCatalog] = await Promise.all([
    listWorktrees(account, repo).catch(() => [] as WorktreeInfo[]),
    repositoryForgeAPI.branches(repo, account).catch(() => null),
  ]);
  const branches: string[] = [];
  const worktreeDirs: string[] = [];
  for (const wt of worktrees) {
    if (wt.branch) branches.push(wt.branch.replace(/^refs\/heads\//, ""));
    const seg = pathOf(wt.path).split(/[\\/]/).filter(Boolean).pop();
    if (seg) worktreeDirs.push(seg);
  }
  if (branchCatalog) {
    if (branchCatalog.current) branches.push(branchCatalog.current);
    for (const row of branchCatalog.branches) {
      if (!row.remote) branches.push(row.name);
      else if (row.localName) branches.push(row.localName);
    }
  }
  return { branches, worktreeDirs };
}

/**
 * Creates a repo worktree inside `<repo>/.worktrees/`, automatically appending `-2`, `-3`, ...
 * if the desired branch name or worktree folder already exists.
 */
export async function addRepoWorktreeUnique(
  account: string,
  repo: string,
  desiredBranch: string,
  options: { base?: string } = {},
): Promise<{ worktree: WorktreeInfo; branch: string; renamed: boolean }> {
  const { branches, worktreeDirs } = await readRepoExistingNames(account, repo);
  const initial = resolveUniqueBranchName(desiredBranch, branches, worktreeDirs);
  let candidate = initial.branch;
  let renamed = initial.renamed;
  for (let attempt = 0; attempt < 10; attempt++) {
    try {
      const worktree = await addRepoWorktree(account, repo, candidate, {
        newBranch: true,
        base: options.base,
      });
      return { worktree, branch: candidate, renamed };
    } catch (error) {
      if (!isBranchCollisionError(error) || attempt === 9) throw error;
      branches.push(candidate);
      worktreeDirs.push(worktreeFolderName(candidate));
      const next = resolveUniqueBranchName(desiredBranch, branches, worktreeDirs);
      candidate = next.branch;
      renamed = true;
    }
  }
  throw new Error("Could not find an available branch name for the new worktree.");
}

export const listWorktrees = (account: string, repo: string) =>
  invoke<WorktreeInfo[]>("host_worktree_list", { account, repo });

export function revealWorktree(account: string, path: string) {
  return invoke<void>("project_reveal_path", { account, path });
}
