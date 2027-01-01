import type { RunFiles } from "./agentEdits";
import type { ProjectAccessClient } from "@misty/core/project/projectAccess";

/** What files were before a run on another computer, by their addresses. */
export async function runFilesElsewhere(
  access: Pick<ProjectAccessClient, "runFiles" | "target">,
  root: string,
  runId: string,
  paths: string[],
  ended: boolean,
): Promise<RunFiles | null> {
  const asked = Date.now();
  const found = await access.runFiles(runId, paths, ended);
  if (!found) return null;
  const sep = access.target.root.includes("\\") ? "\\" : "/";
  const inside = found.inside ? sep + found.inside.replaceAll("/", sep) : "";
  const folder = root.replace(/[\\/]+$/, "") + inside;
  return { ...found, folder, path: found.folder, began: asked - found.age };
}
