export interface BuildThreadLabel {
  id: string;
  name: string;
}

export type BuildCheckoutModeValue = "local" | "worktree" | "existing_worktree" | "machine";

export interface BuildExtraFolder {
  id: string;
  folderId: string;
  folderPath: string;
  checkoutPath: string;
  worktreeMode: BuildCheckoutModeValue;
  worktreeBranch?: string;
  baseBranch?: string;
  carryUncommitted?: boolean;
}

export function normalizeExtraFolders(raw: unknown): BuildExtraFolder[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out: BuildExtraFolder[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const candidate = item as Partial<BuildExtraFolder>;
    const id = typeof candidate.id === "string" ? candidate.id.trim().slice(0, 64) : "";
    const folderId =
      typeof candidate.folderId === "string" ? candidate.folderId.trim().slice(0, 128) : "";
    const folderPath = typeof candidate.folderPath === "string" ? candidate.folderPath.trim() : "";
    const checkoutPath =
      typeof candidate.checkoutPath === "string" && candidate.checkoutPath.trim()
        ? candidate.checkoutPath.trim()
        : folderPath;
    if (!id || !folderId || !folderPath || seen.has(folderPath)) continue;
    seen.add(folderPath);
    const worktreeMode: BuildCheckoutModeValue =
      candidate.worktreeMode === "worktree" || candidate.worktreeMode === "existing_worktree"
        ? candidate.worktreeMode
        : "local";
    out.push({
      id,
      folderId,
      folderPath,
      checkoutPath,
      worktreeMode,
      ...(typeof candidate.worktreeBranch === "string" && candidate.worktreeBranch.trim()
        ? { worktreeBranch: candidate.worktreeBranch.trim().slice(0, 160) }
        : {}),
      ...(typeof candidate.baseBranch === "string" && candidate.baseBranch.trim()
        ? { baseBranch: candidate.baseBranch.trim().slice(0, 160) }
        : {}),
      ...(candidate.carryUncommitted === true ? { carryUncommitted: true } : {}),
    });
    if (out.length >= 16) break;
  }
  return out.length ? out : undefined;
}

export const THREAD_LABEL_PRESETS: readonly BuildThreadLabel[] = [
  { id: "feature", name: "Feature" },
  { id: "bug", name: "Bug" },
  { id: "refactor", name: "Refactor" },
  { id: "review", name: "Review" },
  { id: "planning", name: "Planning" },
  { id: "urgent", name: "Urgent" },
  { id: "design", name: "Design" },
];

export function normalizeThreadLabels(raw: unknown): BuildThreadLabel[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out: BuildThreadLabel[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const candidate = item as Partial<BuildThreadLabel>;
    const id = typeof candidate.id === "string" ? candidate.id.trim().slice(0, 48) : "";
    const name = typeof candidate.name === "string" ? candidate.name.trim().slice(0, 48) : "";
    if (!id || !name || seen.has(id)) continue;
    seen.add(id);
    out.push({ id, name });
    if (out.length >= 12) break;
  }
  return out.length ? out : undefined;
}

/**
 * Whether only the server has a started chat's turns. A Bot's helper sends them there. A chat Misty started by itself
 * is saved on the computer it runs on like any other, and so are older chats that went on from a helper (`subagent:`).
 */
export function turnsAreOnServer(startedBy?: { runId?: string; botId?: string }): boolean {
  if (!startedBy) return false;
  return Boolean(startedBy.botId || (startedBy.runId && !startedBy.runId.startsWith("subagent:")));
}
