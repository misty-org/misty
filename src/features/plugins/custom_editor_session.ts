export type CustomEditorEditResult =
  | { ok: true; version: number }
  | { ok: false; code: "not_permitted" | "conflict" | "too_large"; currentVersion?: number };

export interface CustomEditorInitMessage {
  type: "editor.init";
  fileName: string;
  content: string;
  contentKind: "text" | "bytes";
  version: number;
  readOnly: boolean;
}

const DEFAULT_MAX_BYTES = 8 * 1024 * 1024;
const MAX_UNDO_HISTORY = 50;

function basenameOf(filePath: string): string {
  const clean = filePath.split(/[/\\]/).pop()?.trim();
  return clean || "untitled";
}

export function createCustomEditorSession(options: {
  filePath: string;
  initialContent: string;
  contentKind: "text" | "bytes";
  readOnly: boolean;
  maxBytes?: number;
  onApply: (content: string) => void;
}) {
  const fileName = basenameOf(options.filePath);
  const maxBytes = options.maxBytes ?? DEFAULT_MAX_BYTES;
  let version = 1;
  let content = options.initialContent;
  let readOnly = options.readOnly;
  const undoStack: string[] = [];

  return {
    fileName,
    getVersion: () => version,
    getContent: () => content,
    canUndo: () => undoStack.length > 0 && !readOnly,
    setReadOnly(next: boolean) {
      readOnly = next;
    },
    initMessage(): CustomEditorInitMessage {
      return {
        type: "editor.init",
        fileName,
        content,
        contentKind: options.contentKind,
        version,
        readOnly,
      };
    },
    applyEdit(edit: { baseVersion: number; content: string }): CustomEditorEditResult {
      if (readOnly) return { ok: false, code: "not_permitted" };
      if (edit.baseVersion !== version) {
        return { ok: false, code: "conflict", currentVersion: version };
      }
      if (new TextEncoder().encode(edit.content).length > maxBytes) {
        return { ok: false, code: "too_large" };
      }
      if (edit.content !== content) {
        undoStack.push(content);
        if (undoStack.length > MAX_UNDO_HISTORY) undoStack.shift();
      }
      content = edit.content;
      version += 1;
      options.onApply(content);
      return { ok: true, version };
    },
    undo(): CustomEditorEditResult {
      if (readOnly) return { ok: false, code: "not_permitted" };
      const previous = undoStack.pop();
      if (previous === undefined) return { ok: false, code: "conflict", currentVersion: version };
      content = previous;
      version += 1;
      options.onApply(content);
      return { ok: true, version };
    },
    syncExternal(nextContent: string): number {
      if (nextContent === content) return version;
      content = nextContent;
      version += 1;
      return version;
    },
  };
}
