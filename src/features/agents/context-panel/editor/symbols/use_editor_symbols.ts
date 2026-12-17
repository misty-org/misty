// Orca editor-navigation-shortcuts and Monaco symbol navigation adapted to
// the currently focused Workbench CodeMirror. MIT, Copyright (c) 2026 Lovecast Inc.
import { useCallback, useEffect, useState } from "react";
import type { EditorView } from "@codemirror/view";
import type { Text } from "@codemirror/state";
import { notify, type WorkspaceSymbolAction } from "@misty/ui";
import { errorText } from "@/features/agents/context-panel/project_api";
import { IS_MAC } from "@/features/agents/context-panel/editor/editor_pane_setup";
import { resolveSymbols, type EditorSymbols } from "./symbol_query";
import type { SymbolSite } from "./symbol_syntax";

type Request = {
  action: WorkspaceSymbolAction;
  name: string;
  cursor: number;
  doc: Text;
  host: EditorSymbols;
};
type Open = (action: WorkspaceSymbolAction, at?: number) => void;
export function installSymbolShortcuts(view: EditorView, open: Open, mac = IS_MAC) {
  function modified(event: KeyboardEvent | MouseEvent) {
    return mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  }
  const key = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.repeat || event.isComposing || event.altKey) return;
    let action: WorkspaceSymbolAction | undefined;
    if (event.key === "F12" && !event.ctrlKey && !event.metaKey)
      action = event.shiftKey ? "references" : "definition";
    else if (modified(event) && event.shiftKey) {
      if (event.key.toLowerCase() === "s") action = "workspace";
      // Misty reserves Mod+Shift+O for the camera, even inside an editor.
      if (event.code === "Period" || event.key === ">" || event.key === ".") action = "outline";
    }
    if (!action) return;
    event.preventDefault();
    event.stopPropagation();
    open(action);
  };
  const click = (event: MouseEvent) => {
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      !modified(event) ||
      event.shiftKey ||
      event.altKey
    )
      return;
    // The owner of a decorated Markdown document link handles modifier-click.
    // Identifiers outside these decorations keep their normal definition action.
    if (event.target instanceof Element && event.target.closest(".misty-document-link")) return;
    const at = view.posAtCoords({ x: event.clientX, y: event.clientY });
    if (at === null || !view.state.wordAt(at)) return;
    event.preventDefault();
    event.stopPropagation();
    open("definition", at);
  };
  const element = view.contentDOM;
  element.addEventListener("keydown", key, true);
  element.addEventListener("mousedown", click, true);
  return () => {
    element.removeEventListener("keydown", key, true);
    element.removeEventListener("mousedown", click, true);
  };
}

export function useEditorSymbols(view: EditorView, host?: EditorSymbols) {
  const [request, setRequest] = useState<Request>();
  const [filter, setFilter] = useState("");
  const [response, setResponse] = useState<{ results?: SymbolSite[]; error?: string }>();
  const close = useCallback(() => setRequest(undefined), []);
  const open = useCallback<Open>(
    (action, at) => {
      if (!host || !view.dom.isConnected) return;
      const { doc, selection } = view.state;
      const cursor = at ?? selection.main.head;
      const word = view.state.wordAt(cursor);
      const name = word ? doc.sliceString(word.from, word.to) : "";
      if ((action === "definition" || action === "references") && (!name || name.length > 256)) {
        notify({ message: "Choose a code identifier in this file first." });
        view.focus();
        return;
      }
      setFilter("");
      setResponse(undefined);
      setRequest({ action, cursor, doc, name, host });
    },
    [host, view],
  );
  useEffect(() => (host ? installSymbolShortcuts(view, open) : undefined), [host, open, view]);
  const query = request?.action === "workspace" ? filter.trim() : "";
  useEffect(() => {
    if (!request) return;
    if (host !== request.host || view.state.doc !== request.doc) {
      close();
      return;
    }
    const { action, doc, cursor, name } = request;
    if (action === "workspace" && query.length < 2) return;
    const controller = new AbortController();
    const { signal } = controller;
    const live = () => !signal.aborted && view.dom.isConnected && view.state.doc === doc;
    const run = () => {
      void resolveSymbols(host, {
        action,
        text: doc.toString(),
        cursor,
        signal,
        query: action === "outline" || action === "workspace" ? query : name,
      })
        .then((results) => {
          if (!live()) return;
          if (action === "definition" && results.length === 1) {
            close();
            host.open(results[0]);
          } else setResponse({ results });
        })
        .catch((error: unknown) => {
          if (live()) setResponse({ error: errorText(error) });
        });
    };
    const timer = setTimeout(run, action === "workspace" ? 180 : 0);
    return () => {
      controller.abort();
      clearTimeout(timer);
    };
  }, [request, query, host, view, close]);
  return {
    onSymbol: host ? open : undefined,
    picker:
      request && request.host === host
        ? {
            name: request.name,
            action: request.action,
            query: filter,
            ...response,
            onChange(value: string) {
              if (request.action === "workspace" && filter.trim() !== value.trim())
                setResponse(undefined);
              setFilter(value);
            },
            onSelect(target: Parameters<EditorSymbols["open"]>[0]) {
              if (view.dom.isConnected && view.state.doc === request.doc) host.open(target);
              close();
            },
            onClose: close,
            onFocus() {
              if (view.dom.isConnected) view.focus();
            },
          }
        : undefined,
  };
}
