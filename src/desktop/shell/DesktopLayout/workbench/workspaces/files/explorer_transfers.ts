export interface DropTransferInput {
  paths?: readonly string[];
  uriList?: string;
  filePaths?: readonly string[];
}

export interface CrossCheckoutTransferPlanItem {
  from: string;
  to: string;
  mode: "copy" | "move";
  conflict: boolean;
}

const CONTROL_CHARS = /[\p{Cc}]/u;

function isSafeAbsolutePath(raw: string): boolean {
  const value = raw.trim();
  if (!value || CONTROL_CHARS.test(value)) return false;
  if (!/^(?:\/(?!\/)|[A-Za-z]:[\\/])/.test(value)) return false;
  const segments = value.split(/[\\/]/);
  return !segments.some((seg) => seg === "." || seg === "..");
}

function normalizeRoot(root: string): string {
  const trimmed = root.trim();
  if (!isSafeAbsolutePath(trimmed)) {
    throw new Error("Root folder must be a valid absolute path.");
  }
  return trimmed.replace(/[\\/]+$/, "");
}

function decodeFileUri(uri: string): string | null {
  const trimmed = uri.trim();
  if (!trimmed || trimmed.startsWith("#") || !trimmed.toLowerCase().startsWith("file://")) {
    return null;
  }
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "file:") return null;
    if (parsed.hostname && parsed.hostname !== "localhost") return null;
    const decoded = decodeURIComponent(parsed.pathname);
    return isSafeAbsolutePath(decoded) ? decoded : null;
  } catch {
    return null;
  }
}

/**
 * Extracts and deduplicates safe absolute OS paths from Tauri drop events,
 * `text/uri-list` payloads, or File objects with native `.path` properties.
 */
export function extractDroppedFilePaths(input: DropTransferInput): string[] {
  const out: string[] = [];
  const seen = new Set<string>();

  const push = (candidate: string | null | undefined) => {
    if (!candidate) return;
    const clean = candidate.trim();
    if (!isSafeAbsolutePath(clean) || seen.has(clean)) return;
    seen.add(clean);
    out.push(clean);
  };

  for (const path of input.paths ?? []) push(path);
  for (const path of input.filePaths ?? []) push(path);
  if (input.uriList) {
    for (const line of input.uriList.split(/\r?\n/)) {
      push(decodeFileUri(line));
    }
  }
  return out;
}

/**
 * Plans a safe copy or move of files between two distinct local checkouts /
 * worktrees. Rejects `.git` metadata, path traversal, identical roots, and
 * duplicate destination paths.
 */
export function planCrossCheckoutTransfer(input: {
  sourceRoot: string;
  targetRoot: string;
  relativePaths: readonly string[];
  mode: "copy" | "move";
  existingTargetPaths?: ReadonlySet<string>;
}): CrossCheckoutTransferPlanItem[] {
  const sourceRoot = normalizeRoot(input.sourceRoot);
  const targetRoot = normalizeRoot(input.targetRoot);
  if (sourceRoot === targetRoot) {
    throw new Error("Choose a different target checkout.");
  }

  const plan: CrossCheckoutTransferPlanItem[] = [];
  const seenTargets = new Set<string>();

  for (const rawRel of input.relativePaths) {
    const rel = rawRel.trim().replace(/^\/+/, "");
    if (!rel || CONTROL_CHARS.test(rel)) {
      throw new Error(`Invalid relative path: ${rawRel}`);
    }
    const parts = rel.split(/[\\/]/).filter(Boolean);
    if (
      parts.length === 0 ||
      parts.some((p) => p === "." || p === ".." || p === ".git")
    ) {
      throw new Error(`Unsafe transfer path rejected: ${rawRel}`);
    }
    const normalizedRel = parts.join("/");
    const from = `${sourceRoot}/${normalizedRel}`;
    const to = `${targetRoot}/${normalizedRel}`;
    if (seenTargets.has(to)) {
      throw new Error(`Duplicate destination path: ${normalizedRel}`);
    }
    seenTargets.add(to);
    plan.push({
      from,
      to,
      mode: input.mode,
      conflict: Boolean(input.existingTargetPaths?.has(normalizedRel) || input.existingTargetPaths?.has(to)),
    });
  }

  return plan;
}
