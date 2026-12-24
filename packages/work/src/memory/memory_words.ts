import type { MemoryFileRecord } from "./memory_file_types";

/** Who wrote a memory file and where it came from. `nameOfBot` turns a Bot's ID into its name. */
export function formatMemoryProvenance(
  file: MemoryFileRecord,
  nameOfBot?: (botId: string) => string | undefined,
): string {
  const writer =
    file.last_writer_kind === "bot"
      ? nameOfBot?.(file.last_writer_id) || (nameOfBot ? "a Bot" : file.last_writer_id) || "Bot"
      : file.owner_display_name || "You";
  if (file.origin === "website") {
    return file.source_detail
      ? `Saved by ${writer} from ${file.source_detail}`
      : `Saved by ${writer} from a website`;
  }
  if (file.origin === "agent") {
    return file.source_detail
      ? `Saved by ${writer} from ${file.source_detail}`
      : `Saved by ${writer}`;
  }
  if (file.origin === "teammate") {
    const who = file.owner_display_name || file.owner_user_id || "a teammate";
    return file.source_detail ? `Shared by ${who} from ${file.source_detail}` : `Shared by ${who}`;
  }
  return file.source_detail ? `Edited by you (${file.source_detail})` : "Edited by you";
}

/** How long a file of a Space the owner left can still be moved. */
export function formatMoveDeadline(moveDeadlineAt: string | null, nowMs: number): string {
  if (!moveDeadlineAt) return "30 days left to move";
  const deadlineMs = Date.parse(moveDeadlineAt);
  if (Number.isNaN(deadlineMs)) return "30 days left to move";
  const diffDays = Math.max(0, Math.ceil((deadlineMs - nowMs) / 86_400_000));
  if (diffDays === 0) return "Less than 1 day left";
  return `${diffDays} day${diffDays === 1 ? "" : "s"} left to move`;
}

/** The file a tree node stands for. */
export function extractFileIdFromNodeId(nodeId: string): string | null {
  return nodeId.startsWith("file:") ? nodeId.slice("file:".length) : null;
}

/** The owner's own folder a tree node stands for, or nothing when it isn't theirs. */
export function extractFolderPrefix(nodeId: string): {
  spaceId: string;
  prefix?: string;
} | null {
  const youRoot = /^space:([^:]+):you$/.exec(nodeId);
  if (youRoot?.[1]) return { spaceId: youRoot[1] };
  const folder = /^space:([^:]+):you:folder:(.+)$/.exec(nodeId);
  if (folder?.[1] && folder[2]) return { spaceId: folder[1], prefix: folder[2] };
  return null;
}
