import { useEffect, useRef, useState } from "react";
import { foldCode, unfoldCode, foldAll, unfoldAll } from "@codemirror/language";
import { selectNextOccurrence, selectSelectionMatches } from "@codemirror/search";
import type { EditorView } from "@codemirror/view";
import { useWorkspaceReview } from "./use_workspace_review";
import { useEditorSymbols } from "./symbols/use_editor_symbols";
import {
  WorkspaceEditorTools,
  WorkspaceEditorChanges,
  WorkspaceReviewNote,
  WorkspaceSymbolPicker,
  notify,
  type WorkspaceChangeSnapshot,
} from "@misty/ui";
import { IS_MAC } from "./editor_pane_setup";
import {
  editorPoint,
  revealPoint,
  type WorkspaceEditorBinding,
} from "./workspace_editor_navigation";
import {
  copyEditorContext,
  installWorkspaceEditorActions,
  workspaceSearchSeed,
} from "./workspace_editor_actions";

export function WorkspaceEditorCommands({
  view,
  line,
  column,
  finding,
  onFind,
  binding,
  focused,
  onToggleWordWrap,
  onPreview,
}: {
  view: EditorView;
  line: number;
  column: number;
  finding: boolean;
  onFind(view: EditorView, replace: boolean): void;
  binding: WorkspaceEditorBinding;
  focused: boolean;
  onToggleWordWrap(): void;
  onPreview?(): void;
}) {
  const { navigation, symbols, saved, text, onSearchWorkspace } = binding;
  const { onSymbol, picker } = useEditorSymbols(view, focused ? symbols : undefined);
  const review = useWorkspaceReview(view, focused, binding);
  const [changes, setChanges] = useState<WorkspaceChangeSnapshot>();
  const relative = binding.relative ?? symbols?.relative;
  const readOnly = view.state.readOnly;
  const changed = !readOnly && saved !== text;
  const showChanges = (direction: "previous" | "next") => {
    if (!changed || !view.dom.isConnected) return;
    setChanges({
      path: relative ?? "this file",
      before: saved,
      after: view.state.doc.toString(),
      line,
      direction,
    });
  };
  const focus = () => {
    if (view.dom.isConnected) view.focus();
  };
  const jump = (line: number, column = 1) => {
    if (!view.dom.isConnected) return;
    const point = editorPoint(view, line, column);
    navigation?.onCursor(point.line, point.column, "jump");
    revealPoint(view, point.anchor);
  };
  const handleActionRef = useRef<
    (
      action: Parameters<Parameters<typeof installWorkspaceEditorActions>[1]>[0],
      repeat: boolean,
    ) => boolean
  >(() => false);
  handleActionRef.current = (action, repeat) => {
    if (!view.dom.isConnected) return false;
    if (action === "review-note") {
      if (!review.open) return false;
      if (!repeat) review.open();
    } else if (action === "word-wrap") {
      if (!repeat) onToggleWordWrap();
    } else if (action === "preview") {
      if (!onPreview) return false;
      if (!repeat) onPreview();
    } else if (action === "copy-context") {
      if (!relative) return false;
      if (!repeat) void copyEditorContext(view, relative, false);
    } else {
      if (!changed) return false;
      if (!repeat) showChanges(action === "previous-change" ? "previous" : "next");
    }
    return true;
  };
  const overlayOpen = Boolean(changes || picker || review.dialog);
  useEffect(() => {
    if (!focused || overlayOpen) return;
    return installWorkspaceEditorActions(view.contentDOM, (action, repeat) =>
      handleActionRef.current(action, repeat),
    );
  }, [focused, overlayOpen, view]);
  const closeReview = () => {
    setChanges(undefined);
    focus();
  };
  const stale =
    !!changes && (changes.before !== saved || changes.after !== text || !focused || readOnly);
  return (
    <>
      <WorkspaceEditorTools
        onSymbol={onSymbol}
        line={line}
        column={column}
        lines={view.state.doc.lines}
        readOnly={readOnly}
        finding={finding}
        workspace={{
          copy: !!relative,
          search: !!onSearchWorkspace,
          changed,
          mac: IS_MAC,
          reviewNote: !!review.open,
          documentLinks: !!binding.markdown?.documents,
        }}
        onFocus={focus}
        onJump={jump}
        onAction={(command) => {
          if (!view.dom.isConnected) return;
          if (command === "find" || command === "replace") {
            onFind(view, command === "replace");
            return;
          }
          if (command === "find-workspace") {
            onSearchWorkspace?.(workspaceSearchSeed(view));
            return;
          }
          if (command === "copy-context" || command === "copy-location") {
            if (relative) void copyEditorContext(view, relative, command === "copy-location");
            focus();
            return;
          }
          if (command === "insert-document" || command === "open-document") {
            const documents = binding.markdown?.documents;
            if (!documents || !focused) return;
            focus();
            if (command === "open-document") documents.follow(view);
            else if (!readOnly) documents.insert(view);
            return;
          }
          if (command === "review-note") {
            review.open?.();
            return;
          }
          if (command === "changes") {
            showChanges("next");
            return;
          }
          const actions = {
            "select-next": selectNextOccurrence,
            "select-all": selectSelectionMatches,
            fold: foldCode,
            unfold: unfoldCode,
            "fold-all": foldAll,
            "unfold-all": unfoldAll,
          };
          const applied = actions[command](view);
          if (!applied)
            notify({
              message: command.startsWith("select")
                ? "Select text to find another occurrence."
                : "No matching code region here.",
            });
          focus();
        }}
      />
      {review.dialog && <WorkspaceReviewNote {...review.dialog} />}
      {picker && <WorkspaceSymbolPicker {...picker} />}
      {changes && (
        <WorkspaceEditorChanges
          snapshot={changes}
          stale={stale}
          onClose={closeReview}
          onJump={(line) => {
            if (!stale) jump(line);
            closeReview();
          }}
          onRevert={({ from, to, original }) => {
            // The review is a snapshot. Other windows may save or update the
            // shared draft before this click. Never edit a different snapshot.
            if (
              !stale &&
              !view.state.readOnly &&
              view.dom.isConnected &&
              changes.after === view.state.doc.toString()
            ) {
              view.dispatch({
                changes: { from, to, insert: original },
                selection: { anchor: from },
                userEvent: "edit.revert",
                scrollIntoView: true,
              });
            } else
              notify({
                message: "This file changed. Reopen the review before reverting.",
                tone: "error",
              });
            closeReview();
          }}
        />
      )}
    </>
  );
}
