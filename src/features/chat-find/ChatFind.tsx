import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type RefObject,
} from "react";
import { TextSelect } from "lucide-react";
import {
  commitScrollPosition,
  FIND_CURRENT_HIGHLIGHT,
  FIND_MATCH_HIGHLIGHT,
  FindBar,
  FindRuler,
} from "@misty/ui";
import { useShortcutHandler } from "@/features/shortcuts";
import { highlightSupported } from "./dom_text_search";
import { findMessageMatches, type FindMatch } from "./find_matches";
import { useChatFindStore } from "./find_store";

const history: string[] = [];
const mac = () => navigator.platform.toLowerCase().includes("mac");

function remember(query: string) {
  if (!query.trim()) return;
  const at = history.indexOf(query);
  if (at >= 0) history.splice(at, 1);
  history.push(query);
  if (history.length > 50) history.shift();
}

function selectionIn(root: HTMLElement | null) {
  const selection = window.getSelection();
  if (!root || !selection || selection.isCollapsed || !selection.rangeCount) return null;
  const range = selection.getRangeAt(0);
  return root.contains(range.commonAncestorContainer) ? range.cloneRange() : null;
}

function scrollerOf(node: Node | null) {
  for (let element = node?.parentElement; element; element = element.parentElement)
    if (/(auto|scroll)/.test(getComputedStyle(element).overflowY)) return element;
  return null;
}

function reveal(range: Range) {
  const scroller = scrollerOf(range.startContainer);
  if (!scroller || !range.getBoundingClientRect) return;
  const rect = range.getBoundingClientRect();
  const box = scroller.getBoundingClientRect();
  if (rect.top >= box.top + 80 && rect.bottom <= box.bottom - 160) return;
  scroller.scrollTop += rect.top - box.top - box.height / 2;
  commitScrollPosition(scroller);
}

function clearHighlights() {
  if (!highlightSupported()) return;
  CSS.highlights.delete(FIND_MATCH_HIGHLIGHT);
  CSS.highlights.delete(FIND_CURRENT_HIGHLIGHT);
}

function paint(matches: FindMatch[], current: number) {
  clearHighlights();
  if (!highlightSupported() || !matches.length) return;
  const rest = matches.filter((_, index) => index !== current).map((match) => match.range);
  if (rest.length) CSS.highlights.set(FIND_MATCH_HIGHLIGHT, new Highlight(...rest));
  if (matches[current]) {
    const highlight = new Highlight(matches[current].range);
    highlight.priority = 1;
    CSS.highlights.set(FIND_CURRENT_HIGHLIGHT, highlight);
  }
}

interface ChatFindProps {
  findKey: string;
  rootRef: RefObject<HTMLElement | null>;
  hasOlder?: boolean;
  loadOlder?(): Promise<unknown>;
}

export function ChatFind(props: ChatFindProps) {
  const open = useChatFindStore((state) => state.key === props.findKey);
  useShortcutHandler(
    "chat.search",
    () => {
      const selected = selectionIn(props.rootRef.current)?.toString().trim() ?? "";
      useChatFindStore.getState().open(props.findKey, selected.includes("\n") ? "" : selected);
    },
    () => Boolean(props.rootRef.current?.getClientRects().length),
  );
  return open ? <ChatFindBar {...props} /> : null;
}

function ChatFindBar({ rootRef, hasOlder, loadOlder }: ChatFindProps) {
  const request = useChatFindStore((state) => state.request);
  const [query, setQuery] = useState(() => useChatFindStore.getState().seed);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [regexp, setRegexp] = useState(false);
  const [within, setWithin] = useState<Range | null>(null);
  const [matches, setMatches] = useState<FindMatch[]>([]);
  const [current, setCurrent] = useState(0);
  const [marks, setMarks] = useState<number[]>([]);
  const [box, setBox] = useState<{ top: number; height: number; right: number } | null>(null);
  const [round, setRound] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const picked = useRef<{ messageId: string; nth: number } | null>(null);
  const searched = useRef("");
  const selection = useRef<Range | null>(selectionIn(rootRef.current));
  const recalled = useRef<number | null>(null);
  const loading = useRef(false);
  const exhausted = useRef(false);
  const [opener] = useState(() => document.activeElement as HTMLElement | null);

  useEffect(() => {
    const { seed } = useChatFindStore.getState();
    if (seed) setQuery(seed);
    inputRef.current?.focus();
    inputRef.current?.select();
  }, [request]);

  useEffect(() => {
    const noted = () => {
      selection.current = selectionIn(rootRef.current) ?? selection.current;
    };
    document.addEventListener("selectionchange", noted);
    return () => document.removeEventListener("selectionchange", noted);
  }, [rootRef]);

  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    let frame = 0;
    const observer = new MutationObserver((records) => {
      if (records.every((record) => (record.target as Element).closest?.('[role="search"]')))
        return;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => setRound((value) => value + 1));
    });
    observer.observe(root, { childList: true, characterData: true, subtree: true });
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [rootRef]);

  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    let found = findMessageMatches(root, query, { caseSensitive, wholeWord, regexp });
    if (within)
      found = found.filter(
        ({ range }) =>
          within.comparePoint(range.startContainer, range.startOffset) >= 0 &&
          within.comparePoint(range.endContainer, range.endOffset) <= 0,
      );
    const asked = JSON.stringify([query, caseSensitive, wholeWord, regexp, Boolean(within)]);
    const fresh = searched.current !== asked;
    searched.current = asked;
    let at = found.findIndex(
      (match) => match.messageId === picked.current?.messageId && match.nth === picked.current?.nth,
    );
    if (fresh || at < 0) {
      const top = scrollerOf(found[0]?.range.startContainer ?? null)?.getBoundingClientRect().top;
      at = found.findIndex((match) => match.range.getBoundingClientRect?.().top >= (top ?? 0));
      if (at < 0) at = found.length - 1;
    }
    at = Math.max(0, at);
    picked.current = found[at] ?? null;
    setMatches(found);
    setCurrent(at);
    if (fresh && found[at]) reveal(found[at].range);
  }, [rootRef, query, caseSensitive, wholeWord, regexp, within, round]);

  useEffect(() => {
    paint(matches, current);
    const root = rootRef.current;
    const scroller = scrollerOf(matches[0]?.range.startContainer ?? null);
    if (!root || !scroller || !matches[0]?.range.getBoundingClientRect) {
      setMarks([]);
      return;
    }
    const outer = root.getBoundingClientRect();
    const inner = scroller.getBoundingClientRect();
    setBox({ top: inner.top - outer.top, height: inner.height, right: outer.right - inner.right });
    setMarks(
      matches.map(
        ({ range }) =>
          (range.getBoundingClientRect().top - inner.top + scroller.scrollTop) /
          Math.max(1, scroller.scrollHeight),
      ),
    );
  }, [rootRef, matches, current]);

  useEffect(() => clearHighlights, []);

  useEffect(() => {
    if (!query.trim() || !hasOlder || !loadOlder || loading.current || exhausted.current) return;
    loading.current = true;
    const count = () => rootRef.current?.querySelectorAll("[data-message-id]").length ?? 0;
    const before = count();
    void loadOlder()
      .then(
        () =>
          new Promise<void>((done) =>
            requestAnimationFrame(() => requestAnimationFrame(() => done())),
          ),
      )
      .then(() => {
        exhausted.current = count() <= before;
      })
      .catch(() => {
        exhausted.current = true;
      })
      .finally(() => {
        loading.current = false;
        setRound((value) => value + 1);
      });
  }, [rootRef, query, hasOlder, loadOlder, round]);

  const step = useCallback(
    (by: number) => {
      remember(query);
      if (!matches.length) return;
      const next = (current + by + matches.length) % matches.length;
      picked.current = matches[next]!;
      setCurrent(next);
      reveal(matches[next]!.range);
    },
    [matches, current, query],
  );

  const close = () => {
    remember(query);
    useChatFindStore.getState().close();
    opener?.focus();
  };

  const toggleWithin = () => setWithin((now) => (now ? null : selection.current));

  const shortcut = (event: KeyboardEvent | globalThis.KeyboardEvent) => {
    const command = mac() ? event.metaKey : event.ctrlKey;
    const option = mac() ? event.metaKey && event.altKey : event.altKey;
    if (event.key === "F3" || (command && !event.altKey && event.code === "KeyG"))
      step(event.shiftKey ? -1 : 1);
    else if (option && event.code === "KeyC") setCaseSensitive((value) => !value);
    else if (option && event.code === "KeyW") setWholeWord((value) => !value);
    else if (option && event.code === "KeyR") setRegexp((value) => !value);
    else if (option && event.code === "KeyL") toggleWithin();
    else return false;
    event.preventDefault();
    event.stopPropagation();
    return true;
  };

  const shortcutRef = useRef(shortcut);
  shortcutRef.current = shortcut;
  useEffect(() => {
    const pressed = (event: globalThis.KeyboardEvent) => {
      if (!event.defaultPrevented) shortcutRef.current(event);
    };
    window.addEventListener("keydown", pressed);
    return () => window.removeEventListener("keydown", pressed);
  }, []);

  const recall = (by: number) => {
    const at = (recalled.current ?? history.length) + by;
    if (at < 0 || at >= history.length) return;
    recalled.current = at;
    setQuery(history[at]!);
  };

  const invalid = regexp && !isPattern(query);
  return (
    <>
      <FindBar
        floating
        label="Find in chat"
        find={{
          value: query,
          inputRef,
          onChange: (value) => {
            recalled.current = null;
            setQuery(value);
          },
          onKeyDown: (event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === "Enter") step(event.shiftKey ? -1 : 1);
            else if (event.key === "ArrowUp") recall(-1);
            else if (event.key === "ArrowDown") recall(1);
            else return;
            event.preventDefault();
          },
        }}
        caseSensitive={caseSensitive}
        onCaseSensitive={() => setCaseSensitive((value) => !value)}
        wholeWord={wholeWord}
        onWholeWord={() => setWholeWord((value) => !value)}
        regex={regexp}
        onRegex={() => setRegexp((value) => !value)}
        options={[
          {
            id: "selection",
            icon: TextSelect,
            label: "Find in selection",
            pressed: Boolean(within),
            onToggle: toggleWithin,
          },
        ]}
        count={
          !query.trim()
            ? ""
            : invalid
              ? "Invalid pattern"
              : matches.length
                ? `${current + 1} of ${matches.length}${hasOlder && loading.current ? "+" : ""}`
                : "No results"
        }
        empty={Boolean(query.trim()) && !matches.length}
        canStep={matches.length > 0}
        onPrevious={() => step(-1)}
        onNext={() => step(1)}
        onClose={close}
        onKeyDown={(event) => {
          if (shortcut(event)) return;
          if (event.key !== "Escape") return;
          event.preventDefault();
          event.stopPropagation();
          close();
        }}
      />
      {box && marks.length ? <FindRuler marks={marks} current={current} box={box} /> : null}
    </>
  );
}

function isPattern(query: string) {
  try {
    new RegExp(query);
    return true;
  } catch {
    return false;
  }
}
