import type { Extension } from "@codemirror/state";
import type { EditorSymbols } from "./symbols/symbol_query";
import { useEffect, useRef } from "react";
import { EditorView } from "@codemirror/view";
import { useEditorReveal } from "./editor_reveal";
import { IS_MAC } from "./editor_pane_setup";

export interface WorkspaceNavigation {
  jump: number;
  navigate(direction: "back" | "forward"): boolean;
  onCursor(line: number, column: number, source?: "jump" | "restore"): void;
}

export interface WorkspaceEditorBinding {
  /** Dialog-owned source only. No workspace navigation, shared focus, preview or context actions. */
  privateBuffer?: boolean;
  relative?: string;
  onSearchWorkspace?(query: string): void;
  /** Capture the active document and owner. Only an explicit save may use this callback. */
  beginReview?(): (prompt: string, current: () => boolean) => Promise<void>;
  navigation?: WorkspaceNavigation;
  symbols?: EditorSymbols;
  html?: {
    shown: boolean;
    active: boolean;
    onShow(show: boolean): void;
  };
  markdown?: {
    documents?: {
      extension: Extension;
      insert(view: EditorView): void;
      follow(view: EditorView): void;
    };
    shown: boolean;
    onShow(show: boolean): void;
    render(text: string): React.ReactNode;
  };
  text: string;
  saved: string;
  onChange(text: string): void;
  onSave(): Promise<void>;
  saving: boolean;
  error?: string;
  line?: number;
  column?: number;
  theme: "light" | "dark";
  /** Additional CodeMirror extensions (e.g. inline review, autocomplete, LSP). */
  extraExtensions?: readonly Extension[];
  /** Optional banner/bar rendered directly above the editor surface (e.g. Keep/Undo or inline edit box). */
  topSlot?: React.ReactNode;
  /** Optional extra header buttons rendered next to workspace editor commands. */
  headerExtra?: React.ReactNode;
  /** Callback invoked when the CodeMirror EditorView mounts or unmounts. */
  onEditorView?(view: EditorView | null): void;
}

export function editorPoint(view: EditorView, line: number, column = 1) {
  const row = view.state.doc.line(Math.max(1, Math.min(line, view.state.doc.lines)));
  const offset = Math.min(row.length, Math.max(0, column - 1));
  return { line: row.number, column: offset + 1, anchor: row.from + offset };
}

export function revealPoint(view: EditorView, anchor: number) {
  view.dispatch({
    selection: { anchor },
    userEvent: "select.workspace-restore",
    effects: EditorView.scrollIntoView(anchor, { y: "center" }),
  });
}

export function installEditorHistoryNavigationShortcut(
  target: HTMLElement,
  navigate: WorkspaceNavigation["navigate"],
  mac = IS_MAC,
) {
  const handle = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.isComposing || event.repeat || event.metaKey) return;
    let direction: "back" | "forward" | undefined;
    if (
      mac &&
      event.ctrlKey &&
      !event.altKey &&
      (event.code === "Minus" || event.key === "-" || event.key === "_")
    )
      direction = event.shiftKey ? "forward" : "back";
    if (!mac && event.altKey && !event.ctrlKey && !event.shiftKey) {
      if (event.key === "ArrowLeft") direction = "back";
      if (event.key === "ArrowRight") direction = "forward";
    }
    if (direction && navigate(direction)) {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  // Consume browser history buttons inside this editor only. Input controls
  // and editor popups own their own pointer and keyboard interactions.
  const mouse = (event: MouseEvent) => {
    if ((event.button !== 3 && event.button !== 4) || event.defaultPrevented) return;
    if (
      event.target instanceof Element &&
      event.target.closest("input, textarea, select, .cm-tooltip, .cm-panels")
    )
      return;
    event.preventDefault();
    event.stopPropagation();
    if (event.type === "mouseup") navigate(event.button === 3 ? "back" : "forward");
  };
  target.addEventListener("keydown", handle, true);
  target.addEventListener("mousedown", mouse, true);
  target.addEventListener("mouseup", mouse, true);
  target.addEventListener("auxclick", mouse, true);
  return () => {
    target.removeEventListener("keydown", handle, true);
    target.removeEventListener("mousedown", mouse, true);
    target.removeEventListener("mouseup", mouse, true);
    target.removeEventListener("auxclick", mouse, true);
  };
}

export function useEditorNavigation(
  view: EditorView | null,
  path: string,
  focused: boolean,
  workspace?: { navigation?: WorkspaceNavigation; line?: number; column?: number },
) {
  const mayFocus = useRef(focused);
  useEffect(() => {
    mayFocus.current = focused;
  }, [focused]);
  const reveal = useEditorReveal((state) => (workspace ? null : state.target));
  const navigate = workspace?.navigation?.navigate;
  const jump = workspace?.navigation?.jump;
  const line = workspace?.line;
  const column = workspace?.column;
  useEffect(() => {
    if (!view || !navigate || !focused) return;
    return installEditorHistoryNavigationShortcut(view.dom, navigate);
  }, [view, navigate, focused]);
  useEffect(() => {
    if (!view || !line || !view.dom.isConnected) return;
    revealPoint(view, editorPoint(view, line, column).anchor);
    if (jump && mayFocus.current) view.focus();
  }, [view, line, column, jump]);
  useEffect(() => {
    if (!view || !reveal || reveal.path !== path) return;
    revealPoint(view, editorPoint(view, reveal.line).anchor);
    view.focus();
    useEditorReveal.getState().clear();
  }, [view, reveal, path]);
}
