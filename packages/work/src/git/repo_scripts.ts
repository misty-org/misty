/** The scripts of a project's `misty.json`, with the version of the file they were read from. */
export interface RepoScriptSummary {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
  customScripts?: Record<string, string>;
}

/** The scripts that have something to run, with Misty's own first. */
export function repoScriptsList(
  cfg: RepoScriptSummary | null,
): Array<{ name: string; command: string }> {
  if (!cfg) return [];
  const entries: Array<{ name: string; command: string }> = [];
  for (const key of ["setup", "dev", "settle"] as const) {
    const cmd = cfg.scripts?.[key]?.trim();
    if (cmd) entries.push({ name: key, command: cmd });
  }
  for (const [key, cmd] of Object.entries(cfg.customScripts ?? {})) {
    const trimmed = cmd.trim();
    if (trimmed) entries.push({ name: key, command: trimmed });
  }
  return entries;
}
