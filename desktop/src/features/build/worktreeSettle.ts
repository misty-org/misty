import { invoke } from "@api/native/invoke";
import { isScriptConfigTrusted, trustScriptConfig } from "./scriptTrust";
import type { ScriptTrustPrompt } from "./ScriptTrustDialog";

interface RepoScriptConfig {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
  worktree?: { branchPrefix?: string | null };
  cleanup?: { maxWorktreeAgeDays?: number | null; autoPruneMerged?: boolean };
  cleanupRules?: string[];
}

export interface SettleScriptOutcome {
  ran: boolean;
  trusted: boolean;
  needsTrust: boolean;
  timedOut: boolean;
  exitCode: number | null;
  stdout: string;
  stderr: string;
  error: string | null;
  sourceFile: string | null;
  sha256: string | null;
  command: string | null;
  configRoot: string | null;
}

export interface SettleScriptDescriptor extends ScriptTrustPrompt {
  trusted: boolean;
  configRoot: string;
}

/** Reads `misty.json` for a folder without throwing when absent or unreadable. */
export async function readRepoMistyConfig(folder: string): Promise<RepoScriptConfig | null> {
  if (!folder) return null;
  return invoke<RepoScriptConfig | null>("project_misty_json_read", { folder }).catch(() => null);
}

/**
 * Inspects whether a worktree (or its parent repository) defines a `scripts.settle` hook
 * and whether its SHA-256 digest is already trusted on this computer.
 */
export async function readWorktreeSettle(
  scope: string,
  repoPath: string,
  worktreePath: string,
): Promise<SettleScriptDescriptor | undefined> {
  let configRoot = worktreePath;
  let config =
    worktreePath && worktreePath !== repoPath ? await readRepoMistyConfig(worktreePath) : null;
  if (!config?.scripts?.settle?.trim()) {
    configRoot = repoPath;
    config = await readRepoMistyConfig(repoPath);
  }
  const command = config?.scripts?.settle?.trim();
  const file = config?.sourceFile?.trim() || "misty.json";
  const sha256 = config?.sha256?.trim();
  if (!command || !sha256) return undefined;
  const trusted =
    isScriptConfigTrusted(scope, configRoot, file, sha256) ||
    isScriptConfigTrusted(scope, repoPath, file, sha256);
  return {
    repoPath: configRoot,
    configRoot,
    file,
    sha256,
    scriptName: "settle",
    command,
    trusted,
  };
}

/** Runs the repository/worktree `scripts.settle` script with a 60-second limit enforced natively. */
export function runWorktreeSettle(
  account: string,
  repoRoot: string,
  worktreePath: string,
): Promise<SettleScriptOutcome> {
  return invoke<SettleScriptOutcome>("project_worktree_run_settle", {
    account,
    repoRoot,
    worktreePath,
  });
}

/** Records SHA-256 trust for a settle script config on both the config folder and parent repo. */
export async function trustWorktreeSettle(
  scope: string,
  repoPath: string,
  configRoot: string,
  file: string,
  sha256: string,
): Promise<void> {
  await trustScriptConfig(scope, configRoot, file, sha256);
  if (repoPath && repoPath !== configRoot) {
    await trustScriptConfig(scope, repoPath, file, sha256);
  }
}
