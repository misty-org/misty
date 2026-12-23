import { invoke } from "@/native/invoke";
import { isScriptConfigTrusted } from "./script_trust";
import type { ScriptTrustPrompt } from "./ScriptTrustDialog";

interface RepoScriptConfig {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
}

/** What a repository runs in each new worktree, and whether the person allowed this version of it. */
export async function readWorktreeSetup(
  scope: string,
  repoPath: string,
): Promise<(ScriptTrustPrompt & { trusted: boolean }) | undefined> {
  // Missing or invalid config should never block worktree creation.
  const config = await invoke<RepoScriptConfig | null>("project_misty_json_read", {
    folder: repoPath,
  }).catch(() => null);
  const command = config?.scripts?.setup?.trim();
  const file = config?.sourceFile?.trim() || "misty.json";
  const sha256 = config?.sha256?.trim();
  if (!command || !sha256) return undefined;
  const trusted = isScriptConfigTrusted(scope, repoPath, file, sha256);
  return { repoPath, file, sha256, scriptName: "setup", command, trusted };
}

export const runWorktreeSetup = (repoRoot: string, worktreePath: string) =>
  invoke("project_misty_json_on_worktree_create", { repoRoot, worktreePath });
