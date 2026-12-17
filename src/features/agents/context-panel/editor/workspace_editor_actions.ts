// Adapted from Orca editor/commands/editor-shortcuts.ts and
// editor/contextual-copy/setup-contextual-copy.ts, MIT, Copyright (c) 2026 Lovecast Inc.
import type { EditorView } from "@codemirror/view";
import { notify } from "@misty/ui";
import { IS_MAC } from "./editor_pane_setup";
import {
  formatCopiedSelectionWithContext,
  formatPathLineReference,
  formatSelectionReference,
} from "./workspace_selection_copy";

function languageForPath(relative: string) {
  const name = relative.split("/").at(-1)!;
  const suffix = name.includes(".") ? name.split(".").at(-1)?.toLowerCase() : "";
  if (!suffix || !/^[a-z0-9_+-]{1,20}$/.test(suffix)) return "";
  if (suffix === "txt") return "plaintext";
  if (/^[cm]?ts$/.test(suffix)) return "typescript";
  if (/^[cm]?js$/.test(suffix)) return "javascript";
  return suffix;
}

export function contextualCopy(view: EditorView, relativePath: string, pathOnly = false) {
  const { doc, selection } = view.state;
  const { main } = selection;
  if (pathOnly || main.empty)
    return formatPathLineReference(relativePath, doc.lineAt(main.head).number);
  const language = languageForPath(relativePath);
  return selection.ranges
    .filter((range) => !range.empty)
    .map(({ from, to }) => {
      const end = doc.lineAt(to);
      const args = {
        relativePath,
        language,
        selectedText: doc.sliceString(from, to),
        selection: {
          startLineNumber: doc.lineAt(from).number,
          endLineNumber: end.number,
          endColumn: to - end.from + 1,
        },
      };
      return formatCopiedSelectionWithContext(args) ?? formatSelectionReference(args);
    })
    .join("\n\n");
}

export async function copyEditorContext(view: EditorView, relativePath: string, pathOnly: boolean) {
  try {
    const text = contextualCopy(view, relativePath, pathOnly);
    await navigator.clipboard.writeText(text);
    notify({
      message:
        pathOnly || view.state.selection.main.empty
          ? "Copied path and line."
          : "Copied selection with context.",
    });
  } catch {
    notify({ message: "Couldn’t copy this selection.", tone: "error" });
  }
}

// Workspace text search operates on lines. Never silently shorten a long or
// multi-line selection into a different search.
export function workspaceSearchSeed(view: EditorView) {
  const { doc, selection } = view.state;
  const range = selection.main.empty ? view.state.wordAt(selection.main.head) : selection.main;
  if (!range || range.to - range.from > 2048) return "";
  const text = doc.sliceString(range.from, range.to).trim();
  if (/[\r\n]/.test(text) || new TextEncoder().encode(text).length > 2048) return "";
  return text;
}

type Shortcut =
  "review-note" | "copy-context" | "word-wrap" | "preview" | "next-change" | "previous-change";
export function installWorkspaceEditorActions(
  target: HTMLElement,
  run: (action: Shortcut, repeat: boolean) => boolean,
  mac = IS_MAC,
) {
  const key = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.isComposing || event.getModifierState("AltGraph")) return;
    const mod = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
    const bare = !event.ctrlKey && !event.metaKey;
    const char = event.key.toLowerCase();
    let action: Shortcut | undefined;
    // Orca's Mod+Shift+A already opens T3 Activity. Keep both actions accessible.
    if (bare && !event.altKey && !event.shiftKey && event.key === "F8") action = "review-note";
    else if (bare && !event.altKey && event.key === "F7")
      action = event.shiftKey ? "previous-change" : "next-change";
    else if (bare && event.altKey && !event.shiftKey && (char === "z" || event.code === "KeyZ"))
      action = "word-wrap";
    else if (
      mod &&
      event.altKey &&
      !event.shiftKey &&
      (char === "c" || (mac && event.code === "KeyC"))
    )
      action = "copy-context";
    else if (mod && !event.altKey && event.shiftKey && char === "v") action = "preview";
    if (!action || !run(action, event.repeat)) return;
    event.preventDefault();
    event.stopPropagation();
  };
  target.addEventListener("keydown", key, true);
  return () => target.removeEventListener("keydown", key, true);
}
