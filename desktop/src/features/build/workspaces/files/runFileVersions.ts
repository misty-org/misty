import {
  createProjectAccess,
  resolveProjectTarget,
  type ProjectRunFiles,
} from "@features/agents/remote-projects";
import { type AgentRun } from "@misty/agent-kit/edits/agentReviewStore";
import { agentAccountId } from "@features/agents/runEvents";
import { invoke } from "@api/native/invoke";
import type { RunFiles } from "@misty/agent-kit/edits/agentEdits";
import { runFilesElsewhere } from "@misty/agent-kit/edits/runFiles";

/**
 * What files were before a run, and once it `ended`, what it left different. Only the computer the
 * run was on is asked. `null` when it has no snapshot of the run.
 */
export async function runFileVersions(
  { runId, root }: AgentRun,
  paths: string[],
  ended = false,
): Promise<RunFiles | null> {
  const asked = Date.now();
  if (!root) {
    const args = { runId, paths, ended };
    const found = await invoke<ProjectRunFiles | null>("agent_run_file_versions", args);
    // Windows may spell the folder in its long form.
    const folder = found?.folder.replace(/^\\\\\?\\/, "");
    return found && folder ? { ...found, folder, path: folder, began: asked - found.age } : null;
  }
  const target = resolveProjectTarget(null, agentAccountId(), root);
  return runFilesElsewhere(createProjectAccess(target), root, runId, paths, ended);
}
