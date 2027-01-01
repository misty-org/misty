import {
  getCachedTeamModelGuide,
  resolveActiveTeamEnvSpaceId,
  useTeamEnvStore,
} from "@features/spaces/team-environment";
import {
  appendModelSelectionGuideToContext,
  DEFAULT_MODEL_SELECTION_GUIDE,
  mergeModelSelectionGuides,
  resolveEffectiveModelSelectionGuide,
  useModelSelectionGuideState,
  type EffectiveModelSelectionGuide,
} from "./modelSelectionGuide";

// Never trim selectors or guess a fallback.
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
type WorkerRequest = WorkerSelection & { worktree?: unknown };
export function validWorkerSelection(input: WorkerRequest) {
  if (!selectedWorkerRef(input)) return true;
  return (
    (input.worktree === "new-child" || input.worktree === "new-top-level") &&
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

export interface EffectiveModelSelectionGuideWithTeam extends EffectiveModelSelectionGuide {
  sources: EffectiveModelSelectionGuide["sources"] & {
    team?: string;
  };
}

/**
 * Merges repository, per-folder, active Space team (TEAM-11), and personal global
 * model-selection guides in precedence order (most specific first).
 */
export function mergeModelSelectionGuidesWithTeam(input: {
  repoFileGuide?: string | null;
  workspaceGuide?: string | null;
  teamGuide?: string | null;
  globalGuide?: string | null;
}): EffectiveModelSelectionGuideWithTeam {
  const team = input.teamGuide?.trim() || undefined;
  const base = mergeModelSelectionGuides({
    repoFileGuide: input.repoFileGuide,
    workspaceGuide: input.workspaceGuide,
    globalGuide: input.globalGuide,
  });
  if (!team) return base;

  const sections: string[] = [];
  if (base.sources.repoFile) {
    sections.push(`## Repository guide (.misty/model-guide.md)\n${base.sources.repoFile}`);
  }
  if (base.sources.workspace) {
    sections.push(`## Folder guide\n${base.sources.workspace}`);
  }
  sections.push(`## Space team guide\n${team}`);
  if (base.sources.global) {
    sections.push(`## Global guide\n${base.sources.global}`);
  }

  const merged = sections.join("\n\n");
  const promptBlock = [
    "# Model & agent selection guide",
    "Follow the instructions below when choosing an agent CLI, model, or reasoning effort for delegated work. More specific repository, folder, and Space team rules take precedence over personal global defaults.",
    merged,
  ].join("\n\n");

  return {
    merged,
    promptBlock,
    sources: {
      ...base.sources,
      team,
    },
  };
}

/**
 * Resolves the active model & agent selection guide for a coordinator run or agent chat.
 * Reads persisted global + per-folder guides (`shell.model-selection-guides.v1`), any
 * checked-in `<folder>/.misty/model-guide.md` file, and the active Space's cached team
 * model guide (TEAM-11).
 */
export async function modelSelectionGuideForRun(input: {
  account?: string;
  folder?: string;
  spaceId?: string;
  refresh?: boolean;
}): Promise<EffectiveModelSelectionGuideWithTeam> {
  const local = await resolveEffectiveModelSelectionGuide(input);
  let cachedTeam = getCachedTeamModelGuide(input.spaceId);
  if (!cachedTeam && input.refresh) {
    const activeSpaceId = resolveActiveTeamEnvSpaceId(input.spaceId);
    if (activeSpaceId) {
      await useTeamEnvStore
        .getState()
        .loadEnvironment(activeSpaceId)
        .catch(() => null);
      cachedTeam = getCachedTeamModelGuide(activeSpaceId);
    }
  }
  if (!cachedTeam) return local;
  return mergeModelSelectionGuidesWithTeam({
    repoFileGuide: local.sources.repoFile,
    workspaceGuide: local.sources.workspace,
    teamGuide: cachedTeam.content,
    globalGuide: local.sources.global,
  });
}

export {
  appendModelSelectionGuideToContext,
  DEFAULT_MODEL_SELECTION_GUIDE,
  useModelSelectionGuideState,
};
