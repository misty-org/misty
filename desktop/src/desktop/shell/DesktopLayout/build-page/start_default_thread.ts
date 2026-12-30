import type { TerminalAgentId } from "@/features/agents";
import { seedEngineChoices } from "@/features/agents/composer_controls";
import {
  createBuildThread,
  defaultBuildEngine,
  type BuildCheckoutMode,
  type BuildThread,
} from "./build_threads";
import { takeFolderPlace } from "./machine/run_place";
import { updateLocalRepository, type LocalRepositoryEntry } from "./repository_registry";

/**
 * Starts a new Build thread in `repo`, defaulting to the last-used agent, model and effort,
 * unfolding the folder in the sidebar, and applying its configured run place (folder, worktree or VM).
 */
export function startDefaultBuildThread(input: {
  account: string;
  scope: string;
  repo: Pick<LocalRepositoryEntry, "id" | "path" | "isGit" | "folded">;
  mode?: BuildCheckoutMode;
  engine?: TerminalAgentId;
}): BuildThread {
  const mode: BuildCheckoutMode = input.repo.isGit ? (input.mode ?? "local") : "local";
  const engine = input.engine ?? defaultBuildEngine(input.scope);
  const created = createBuildThread(input.scope, {
    folderId: input.repo.id,
    folderPath: input.repo.path,
    worktreeMode: mode,
    engine,
  });
  seedEngineChoices(input.account, created.id, created.engine);
  if (input.repo.folded) updateLocalRepository(input.scope, input.repo.id, { folded: false });
  void takeFolderPlace(input.scope, created);
  return created;
}
