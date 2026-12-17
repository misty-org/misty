// Adapted from Orca terminal-pane/search/TerminalSearch.tsx (MIT, Copyright (c) 2026 Lovecast Inc.).
import { FindBar } from "@misty/ui";
import { SearchAddon } from "@xterm/addon-search";
import type { Terminal } from "@xterm/xterm";
import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type RefObject,
} from "react";
import { claimShortcuts } from "@/features/shortcuts";
import { findMatchKey, isTerminalFindKey, scrollTerminalKey } from "./mode_keys";
import { searchTerminal, terminalSearchColors, validTerminalQuery } from "./terminal_search";

const noResults = { resultIndex: -1, resultCount: 0 };

interface Props {
  term: Terminal;
  onClose(): void;
}

export function TerminalFind({ term, onClose }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const addon = useRef<SearchAddon | null>(null);
  const [query, setQuery] = useState(() => {
    const selected = term.getSelection();
    return validTerminalQuery(selected) && !/[\r\n]/.test(selected) ? selected : "";
  });
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [regex, setRegex] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [results, setResults] = useState(noResults);
  const searched = useRef(false);

  useLayoutEffect(() => {
    const search = new SearchAddon();
    term.loadAddon(search);
    addon.current = search;
    const listener = search.onDidChangeResults(setResults);
    input.current?.focus();
    input.current?.select();
    return () => {
      listener.dispose();
      if (searched.current) term.clearSelection();
      search.dispose();
      addon.current = null;
    };
  }, [term]);

  const run = useCallback(
    (reverse: boolean, incremental = false) => {
      const search = addon.current;
      if (!search) return;
      if (!query || !validTerminalQuery(query)) {
        if (searched.current) {
          search.clearDecorations();
          term.clearSelection();
          searched.current = false;
        }
        setResults(noResults);
        return;
      }
      searched.current = true;
      const found = searchTerminal(
        search,
        query,
        {
          caseSensitive,
          regex,
          wholeWord,
          incremental,
          decorations: terminalSearchColors(term.options.theme),
        },
        reverse,
      );
      if (!found) {
        setResults(noResults);
        term.clearSelection();
      }
    },
    [term, query, caseSensitive, regex, wholeWord],
  );

  useLayoutEffect(() => {
    // A changed option may still have the very same text. Invalidate the
    // addon's cached decoration set so all hits receive the new filter.
    const refresh = () => {
      addon.current?.clearDecorations();
      run(false, true);
    };
    refresh();
    if (!query || !validTerminalQuery(query)) return;
    const observer = new MutationObserver(refresh);
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["class", "style", "data-theme"],
    });
    return () => observer.disconnect();
  }, [query, run]);

  // Orca's Mod+G navigation is scoped to the open search and its own PTY.
  useLayoutEffect(() => {
    if (!query || !validTerminalQuery(query)) return;
    const host = term.element;
    const field = input.current;
    const releaseHost = host && claimShortcuts(host, findMatchKey);
    const releaseField = field && claimShortcuts(field, findMatchKey);
    const navigate = (event: globalThis.KeyboardEvent) => {
      if (!findMatchKey(event) || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) run(event.shiftKey);
    };
    host?.addEventListener("keydown", navigate, true);
    field?.addEventListener("keydown", navigate, true);
    return () => {
      releaseHost?.();
      releaseField?.();
      host?.removeEventListener("keydown", navigate, true);
      field?.removeEventListener("keydown", navigate, true);
    };
  }, [query, run, term]);

  const { resultCount, resultIndex } = results;
  const count = !validTerminalQuery(query)
    ? "Too long"
    : resultCount > 0 && resultIndex < 0
      ? `${resultCount}+`
      : `${resultIndex + 1}/${resultCount}`;
  return (
    <div
      data-terminal-find=""
      className="contents"
      onContextMenu={(event) => event.stopPropagation()}
    >
      <FindBar
        floating
        label="Find in terminal"
        find={{
          value: query,
          inputRef: input,
          onChange: setQuery,
          onKeyDown: (event) => {
            if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
            event.preventDefault();
            run(event.shiftKey);
          },
        }}
        count={count}
        empty={Boolean(query) && !resultCount}
        canStep={resultCount > 0}
        caseSensitive={caseSensitive}
        onCaseSensitive={() => setCaseSensitive((v) => !v)}
        wholeWord={wholeWord}
        onWholeWord={() => setWholeWord((v) => !v)}
        regex={regex}
        onRegex={() => setRegex((v) => !v)}
        onPrevious={() => run(true)}
        onNext={() => run(false)}
        onClose={onClose}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Escape") {
            event.preventDefault();
            onClose();
          } else if (isTerminalFindKey(event.nativeEvent)) {
            event.preventDefault();
            input.current?.select();
          }
        }}
      />
    </div>
  );
}

export function useTerminalFind(
  hostRef: RefObject<HTMLElement | null>,
  liveTerm: RefObject<Terminal | null>,
  shell: boolean,
  enabled: boolean,
  id: string,
) {
  const [term, setTerm] = useState<Terminal | null>(null);
  useLayoutEffect(() => {
    setTerm(null);
  }, [enabled, id]);
  const open = enabled
    ? () => {
        const host = hostRef.current;
        if (!host || host.closest('[inert], [hidden], [aria-hidden="true"]')) return;
        if (term) {
          host.parentElement
            ?.querySelector<HTMLInputElement>("[data-terminal-find] input")
            ?.select();
        } else setTerm(liveTerm.current);
      }
    : undefined;
  const onKeyDownCapture = (event: KeyboardEvent) => {
    if (!open || event.defaultPrevented) return;
    if (scrollTerminalKey(event.nativeEvent)) {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "ArrowUp") liveTerm.current?.scrollToTop();
      else liveTerm.current?.scrollToBottom();
      return;
    }
    if (shell || !isTerminalFindKey(event.nativeEvent)) return;
    event.preventDefault();
    event.stopPropagation();
    if (!event.repeat) open();
  };
  const close = () => {
    setTerm(null);
    if (term === liveTerm.current) term?.focus();
  };
  return {
    open,
    onKeyDownCapture,
    view: enabled && term ? <TerminalFind term={term} onClose={close} /> : null,
  };
}
