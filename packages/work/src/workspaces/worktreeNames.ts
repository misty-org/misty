import type { GitBranchCatalog } from "@misty-ui/shared/review";

// Keep the Settings editor, saved values and every form on the same
// conservative subset of Git names. A slash never becomes a folder separator.
export function isSimpleBranch(branch: string) {
  return (
    /^[A-Za-z0-9_][A-Za-z0-9_.-]{0,100}$/.test(branch) &&
    !branch.includes("..") &&
    !branch.endsWith(".") &&
    !branch.endsWith(".lock")
  );
}

export function worktreePrefix(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!trimmed) return "";
  // Leave room for the slash and at least one character of the branch name.
  const prefix = trimmed.replace(/\/$/, "");
  return prefix.length <= 99 && prefix.split("/").every(isSimpleBranch) ? prefix : null;
}

// Branch prefixes never become nested paths. The simple folder chosen here
// also appears in the confirmation, including for an existing branch.
export function worktreeFolderName(branch: string) {
  return branch.trim().replaceAll("/", "-");
}

// The branch picker advertises exactly what the existing worktree action accepts.
export function allowedWorkspaceRef(value: string, mode: "base" | "existing") {
  return (
    !!value &&
    value.split("/").every(isSimpleBranch) &&
    (mode === "base" ? value.length <= 160 : isSimpleBranch(worktreeFolderName(value)))
  );
}

/** What is wrong with a new branch's name. A prefix alone is a name that isn't finished yet. */
export function branchProblem(branch: string) {
  const name = branch.trim();
  return name && !name.endsWith("/") && !allowedWorkspaceRef(name, "existing")
    ? "Enter a valid branch name."
    : undefined;
}

// Suggest only refs that exist in this linked checkout. Never fetch, choose
// the first remote, or resolve a name that might also be a local branch.
export function suggestedWorktreeBase(catalog: GitBranchCatalog) {
  if (!catalog.current) return "";
  const ref = catalog.upstream || "refs/remotes/origin/" + catalog.current;
  return allowedWorkspaceRef(ref, "base") &&
    catalog.branches.some((row) => row.remote && "refs/remotes/" + row.name === ref)
    ? ref
    : "";
}

/** A checkout's branch as people name it. */
export const checkoutBranch = (tree: {
  branch?: string | null;
  detached?: boolean;
  bare?: boolean;
}) =>
  tree.branch?.replace(/^refs\/heads\//, "") ||
  (tree.detached ? "Detached HEAD" : tree.bare ? "Bare repository" : "Worktree");

/** What is worth saying about a checkout in a list. */
export const checkoutNote = (tree: { main?: boolean; prunable?: boolean }) =>
  tree.main ? "default" : tree.prunable ? "prunable" : undefined;

/** A checkout's name: what the person called its workspace, or its branch. */
export const checkoutName = (repository: string, branch: string, workspace?: string) =>
  workspace && workspace !== checkoutTitle(repository, branch) ? workspace : branch;

/** What a workspace opened on a repository's checkout is called until the person names it. */
export const checkoutTitle = (repository: string, branch: string) => `${repository}, ${branch}`;
