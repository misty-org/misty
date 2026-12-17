// Orca worker-launch-handler.ts and worker-worktree-creation.ts (298e0587,
// MIT © 2026 Lovecast Inc.). Never trim selectors or guess a fallback.
export interface WorkerSelection {
  repo?: string;
  baseBranch?: string;
}

export const repoPattern =
  /^(?:github\.com\/[a-z0-9_][a-z0-9._-]*\/[a-z0-9_][a-z0-9._-]*|gitlab\.com(?:\/[a-z0-9_][a-z0-9._-]*){2,})$/;
export const branchPattern = /^[a-zA-Z0-9_][a-zA-Z0-9._-]*(?:\/[a-zA-Z0-9_][a-zA-Z0-9._-]*)*$/;
export function workerRepo(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value.length <= 255 &&
    repoPattern.test(value) &&
    !value.includes("..") &&
    !value.endsWith(".git") &&
    !value.split("/").some((segment) => segment.endsWith(".") || segment.endsWith(".lock"))
  );
}
export function workerBaseBranch(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value.length <= 255 &&
    branchPattern.test(value) &&
    value !== "HEAD" &&
    !value.startsWith("refs/") &&
    !value.includes("..") &&
    !value.split("/").some((segment) => segment.endsWith(".") || segment.endsWith(".lock"))
  );
}
export function selectedWorkerRef(input: WorkerSelection) {
  return input.repo !== undefined || input.baseBranch !== undefined;
}
export function workerSelection(input: WorkerSelection) {
  return {
    ...(input.repo !== undefined ? { repo: input.repo } : {}),
    ...(input.baseBranch !== undefined ? { baseBranch: input.baseBranch } : {}),
  };
}
type WorkerRequest = WorkerSelection & { worktree?: unknown; browser?: unknown };
export function validWorkerSelection(input: WorkerRequest) {
  if (!selectedWorkerRef(input)) return true;
  return (
    (input.worktree === "new-child" || input.worktree === "new-top-level") &&
    (input.browser === false || input.browser === undefined) &&
    workerBaseBranch(input.baseBranch) &&
    (input.repo === undefined || (input.worktree === "new-top-level" && workerRepo(input.repo)))
  );
}
export function sameWorkerSelection(a: WorkerRequest, b: WorkerRequest) {
  return a.worktree === b.worktree && a.repo === b.repo && a.baseBranch === b.baseBranch;
}

export function recordedSelection(entry: {
  workerWorktree?: string;
  workerRepo?: string;
  workerBaseBranch?: string;
}) {
  return {
    worktree: entry.workerWorktree,
    repo: entry.workerRepo,
    baseBranch: entry.workerBaseBranch,
  };
}
