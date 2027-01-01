import { listen } from "@tauri-apps/api/event";
import { invoke } from "@api/native/invoke";
import { isScriptConfigTrusted } from "./scriptTrust";
import type { ScriptTrustPrompt } from "./ScriptTrustDialog";

interface RepoScriptConfig {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
}

export interface SetupStreamOutcome {
  ok: boolean;
  exitCode?: number | null;
  output: string;
  error?: string | null;
  command?: string | null;
  copiedFiles: string[];
  symlinkedFiles: string[];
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

export async function runWorktreeSetupVisible(
  runId: string,
  repoRoot: string,
  worktreePath: string,
  onChunk: (chunk: string) => void,
): Promise<SetupStreamOutcome> {
  const unlisten = await listen<{ runId?: string; chunk?: string }>(
    "misty:worktree-setup-log",
    (event) => {
      if (event.payload?.runId === runId && typeof event.payload.chunk === "string") {
        onChunk(event.payload.chunk);
      }
    },
  ).catch(() => () => {});
  try {
    return await invoke<SetupStreamOutcome>("project_misty_json_run_setup_visible", {
      runId,
      repoRoot,
      worktreePath,
    });
  } finally {
    unlisten();
  }
}
