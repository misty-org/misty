import {
  createProjectAccess,
  resolveProjectTarget,
  type AgentRun,
  type ProjectRunFiles,
} from "@/features/editor";
import { agentAccountId } from "@/features/agents/run_events";
import { invoke } from "@/native/invoke";

export interface RunFiles extends Omit<ProjectRunFiles, "inside" | "age"> {
  /** The same folder as its own computer writes it. */
  path: string;
  /** When the run began, by this computer's clock and never too late. */
  began: number;
}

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
  const found = await createProjectAccess(target).runFiles(runId, paths, ended);
  if (!found) return null;
  const sep = target.root.includes("\\") ? "\\" : "/";
  const inside = found.inside ? sep + found.inside.replaceAll("/", sep) : "";
  const folder = root.replace(/[\\/]+$/, "") + inside;
  return { ...found, folder, path: found.folder, began: asked - found.age };
}
