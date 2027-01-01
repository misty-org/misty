export interface EditArgs {
  filePath?: string;
  oldString?: string;
  newString?: string;
  content?: string;
  patch?: string;
}

export function parseEditArgs(args: unknown): EditArgs | null {
  if (!args || typeof args !== "object") return null;
  const obj = args as Record<string, unknown>;
  const filePath =
    typeof obj.file_path === "string"
      ? obj.file_path
      : typeof obj.filePath === "string"
        ? obj.filePath
        : typeof obj.path === "string"
          ? obj.path
          : undefined;

  const oldString =
    typeof obj.old_string === "string"
      ? obj.old_string
      : typeof obj.oldString === "string"
        ? obj.oldString
        : typeof obj.oldText === "string"
          ? obj.oldText
          : undefined;

  const newString =
    typeof obj.new_string === "string"
      ? obj.new_string
      : typeof obj.newString === "string"
        ? obj.newString
        : typeof obj.newText === "string"
          ? obj.newText
          : undefined;

  const content = typeof obj.content === "string" ? obj.content : undefined;
  const patch =
    typeof obj.patch === "string" ? obj.patch : typeof obj.diff === "string" ? obj.diff : undefined;

  if (!oldString && !newString && !content && !patch) return null;
  return { filePath, oldString, newString, content, patch };
}

export interface DiffLine {
  type: "add" | "del" | "ctx" | "header";
  text: string;
  oldLineNo?: number;
  newLineNo?: number;
}

export function computeDiffLines(oldStr?: string, newStr?: string): DiffLine[] {
  const oldLines = oldStr !== undefined ? oldStr.split("\n") : [];
  const newLines = newStr !== undefined ? newStr.split("\n") : [];
  const lines: DiffLine[] = [];

  let oldIdx = 1;
  let newIdx = 1;

  if (oldStr !== undefined && (newStr === undefined || newStr === "")) {
    for (const l of oldLines) {
      lines.push({ type: "del", text: l, oldLineNo: oldIdx++ });
    }
    return lines;
  }

  if (newStr !== undefined && (oldStr === undefined || oldStr === "")) {
    for (const l of newLines) {
      lines.push({ type: "add", text: l, newLineNo: newIdx++ });
    }
    return lines;
  }

  let startCommon = 0;
  while (
    startCommon < oldLines.length &&
    startCommon < newLines.length &&
    oldLines[startCommon] === newLines[startCommon]
  ) {
    lines.push({
      type: "ctx",
      text: oldLines[startCommon]!,
      oldLineNo: oldIdx++,
      newLineNo: newIdx++,
    });
    startCommon++;
  }

  let oldEnd = oldLines.length - 1;
  let newEnd = newLines.length - 1;
  const suffixLines: DiffLine[] = [];
  while (oldEnd >= startCommon && newEnd >= startCommon && oldLines[oldEnd] === newLines[newEnd]) {
    suffixLines.push({
      type: "ctx",
      text: oldLines[oldEnd]!,
      oldLineNo: oldEnd + 1,
      newLineNo: newEnd + 1,
    });
    oldEnd--;
    newEnd--;
  }

  for (let i = startCommon; i <= oldEnd; i++) {
    lines.push({ type: "del", text: oldLines[i]!, oldLineNo: oldIdx++ });
  }
  for (let j = startCommon; j <= newEnd; j++) {
    lines.push({ type: "add", text: newLines[j]!, newLineNo: newIdx++ });
  }

  return [...lines, ...suffixLines.reverse()];
}

export function parsePatchLines(patch: string): DiffLine[] {
  const rawLines = patch.split("\n");
  const lines: DiffLine[] = [];
  let oldLine = 1;
  let newLine = 1;

  for (const raw of rawLines) {
    if (raw.startsWith("@@")) {
      lines.push({ type: "header", text: raw });
      const m = raw.match(/@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/);
      if (m) {
        oldLine = parseInt(m[1]!, 10);
        newLine = parseInt(m[2]!, 10);
      }
    } else if (raw.startsWith("-")) {
      lines.push({ type: "del", text: raw.slice(1), oldLineNo: oldLine++ });
    } else if (raw.startsWith("+")) {
      lines.push({ type: "add", text: raw.slice(1), newLineNo: newLine++ });
    } else {
      const text = raw.startsWith(" ") ? raw.slice(1) : raw;
      lines.push({
        type: "ctx",
        text,
        oldLineNo: oldLine++,
        newLineNo: newLine++,
      });
    }
  }
  return lines;
}

export interface EditLineStat {
  additions: number;
  deletions: number;
}

export function countEditLines(args: unknown): EditLineStat | null {
  const edit = parseEditArgs(args);
  if (!edit) return null;
  let additions = 0;
  let deletions = 0;
  if (edit.patch) {
    // A file's own header lines start with the same signs, before its first part.
    let inside = !/^(?:diff --git|--- )/.test(edit.patch);
    for (const line of edit.patch.split("\n")) {
      if (line.startsWith("@@")) inside = true;
      else if (line.startsWith("diff --git ")) inside = false;
      if (!inside) continue;
      if (line.startsWith("+")) additions++;
      else if (line.startsWith("-")) deletions++;
    }
    return { additions, deletions };
  }
  if (edit.content !== undefined) {
    return { additions: edit.content.split("\n").length, deletions: 0 };
  }
  const oldLines = edit.oldString === undefined ? [] : edit.oldString.split("\n");
  const newLines = edit.newString === undefined ? [] : edit.newString.split("\n");
  if (edit.oldString !== undefined && !edit.newString) {
    return { additions: 0, deletions: oldLines.length };
  }
  if (edit.newString !== undefined && !edit.oldString) {
    return { additions: newLines.length, deletions: 0 };
  }
  let start = 0;
  while (start < oldLines.length && start < newLines.length && oldLines[start] === newLines[start])
    start++;
  let oldEnd = oldLines.length;
  let newEnd = newLines.length;
  while (oldEnd > start && newEnd > start && oldLines[oldEnd - 1] === newLines[newEnd - 1]) {
    oldEnd--;
    newEnd--;
  }
  return { additions: newEnd - start, deletions: oldEnd - start };
}

export function isEditToolName(name: string): boolean {
  const last =
    name
      .toLowerCase()
      .split(/__|[./:\\]/)
      .filter(Boolean)
      .pop() ?? "";
  const first = last.split(/\s+/)[0]!.replace(/-/g, "_");
  return [
    "write",
    "edit",
    "write_file",
    "edit_file",
    "apply_patch",
    "patch",
    "notebook_edit",
    "notebookedit",
    "multiedit",
    "multi_edit",
    "str_replace",
    "str_replace_editor",
    "file_change",
    "file_write",
    "file_edit",
    "write_to_file",
    "replace_in_file",
    "filechange",
  ].includes(first);
}
