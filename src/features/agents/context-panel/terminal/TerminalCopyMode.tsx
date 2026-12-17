// Herdr src/client/shell/copy_mode.rs (Apache-2.0, fc0f99a5), adapted to Misty's PTY snapshot.
import { IconButton, PaneLoading, SearchField, Text, Textarea, notify } from "@misty/ui";
import { ArrowDown, ArrowUp, Copy, X } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { errorText } from "@/features/agents/context-panel/project_api";
import { copyRange, lineStart, moveCursor, searchOffsets, type Anchor } from "./copy_mode";

interface CopyProps {
  read(): Promise<string>;
  onExit(): void;
}

export function TerminalCopyMode({ read, onExit }: CopyProps) {
  const [text, setText] = useState<string>();
  const [error, setError] = useState<string | null>(null);
  const [attempt, retry] = useState(0);
  useEffect(() => {
    let cancelled = false;
    void read()
      .then((result) => {
        if (!cancelled) setText(result.replace(/\r\n?/g, "\n").replace(/\n+$/, ""));
      })
      .catch((reason) => {
        if (!cancelled) setError(errorText(reason));
      });
    return () => {
      cancelled = true;
    };
  }, [read, attempt]);

  return (
    <div
      data-terminal-copy=""
      className="absolute inset-0 flex min-h-0 min-w-0 flex-col gap-1 p-1"
      onContextMenu={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (!event.defaultPrevented && event.key === "Escape") onExit();
      }}
    >
      {text === undefined ? (
        <>
          <IconButton label="Close scrollback" className="self-end" onClick={onExit}>
            <X />
          </IconButton>
          <PaneLoading
            inline
            label="Reading scrollback"
            what="terminal scrollback"
            error={error}
            onRetry={() => {
              setError(null);
              retry((n) => n + 1);
            }}
          />
        </>
      ) : (
        <Scrollback text={text} onExit={onExit} />
      )}
    </div>
  );
}

function Scrollback({ text, onExit }: { text: string; onExit(): void }) {
  const field = useRef<HTMLInputElement>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const [cursor, setCursor] = useState(() => lineStart(text, text.length));
  const [anchor, setAnchor] = useState<Anchor>();
  const [query, setQuery] = useState("");
  const [backwards, setBackwards] = useState(false);
  const matches = useMemo(() => searchOffsets(text, query), [text, query]);
  const index = query ? matches.indexOf(cursor) : -1;
  const jump = (reverse: boolean) => {
    const next = reverse
      ? (matches.findLast((i) => i < cursor) ?? matches.at(-1))
      : (matches.find((i) => i > cursor) ?? matches[0]);
    if (next !== undefined) setCursor(next);
    area.current?.focus();
  };

  useLayoutEffect(() => {
    area.current?.focus();
  }, []);
  useLayoutEffect(() => {
    const box = area.current!;
    const [start, end] = anchor
      ? copyRange(text, anchor, cursor)
      : [cursor, index < 0 ? cursor : cursor + query.length];
    box.setSelectionRange(start, end, anchor && anchor.offset > cursor ? "backward" : "forward");
    const height = parseFloat(getComputedStyle(box).lineHeight);
    if (height > 0) {
      const top = (text.slice(0, cursor).split("\n").length - 1) * height;
      if (top < box.scrollTop || top + height > box.scrollTop + box.clientHeight) {
        box.scrollTop = Math.max(0, top - box.clientHeight / 2);
      }
    }
  }, [cursor, anchor, text, query, index]);

  const copy = async () => {
    const { selectionStart, selectionEnd } = area.current!;
    const selection = text.slice(selectionStart, selectionEnd);
    try {
      if (selection) await navigator.clipboard.writeText(selection);
      if (area.current) onExit();
    } catch (reason) {
      if (area.current) notify({ tone: "error", message: errorText(reason) });
    }
  };

  const keyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing || event.altKey || event.metaKey) return;
    const key = event.ctrlKey ? "Ctrl+" + event.key : event.key;
    const box = event.currentTarget;
    const rows = Math.floor(box.clientHeight / parseFloat(getComputedStyle(box).lineHeight)) || 1;
    const next = moveCursor(text, cursor, key, rows);
    if (next !== null) setCursor(next);
    else if (key === "q") onExit();
    else if (key === "Enter" || key === "y") void copy();
    else if (key === "v" || key === "V" || key === " ")
      setAnchor({ offset: cursor, linewise: key === "V" });
    else if (key === "/" || key === "?") {
      setBackwards(key === "?");
      field.current?.focus();
      field.current?.select();
    } else if (key === "n" || key === "N") jump(key === "n" ? backwards : !backwards);
    else if (key === "Escape" && (anchor || query || box.selectionStart !== box.selectionEnd)) {
      setAnchor(undefined);
      setQuery("");
      box.setSelectionRange(cursor, cursor);
    } else return;
    event.preventDefault();
  };

  return (
    <>
      <div className="flex min-w-0 shrink-0 items-center gap-1">
        <SearchField
          ref={field}
          aria-label="Search scrollback"
          placeholder="Search scrollback"
          containerClassName="flex-1"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === "Enter") {
              event.preventDefault();
              jump(event.shiftKey ? !backwards : backwards);
            }
            if (event.key === "Escape") {
              event.preventDefault();
              setQuery("");
              area.current?.focus();
            }
          }}
        />
        {query ? (
          <Text as="span" size="meta" tone="muted" bare aria-live="polite">
            {index + 1}/{matches.length}
          </Text>
        ) : null}
        <IconButton label="Previous match" disabled={!matches.length} onClick={() => jump(true)}>
          <ArrowUp />
        </IconButton>
        <IconButton label="Next match" disabled={!matches.length} onClick={() => jump(false)}>
          <ArrowDown />
        </IconButton>
        <IconButton label="Copy selection" onClick={() => void copy()}>
          <Copy />
        </IconButton>
        <IconButton label="Close scrollback" onClick={onExit}>
          <X />
        </IconButton>
      </div>
      <Textarea
        ref={area}
        variant="code"
        readOnly
        value={text}
        aria-label="Terminal scrollback"
        className="min-h-0 min-w-0 flex-1 resize-none"
        onKeyDown={keyDown}
        onPointerUp={(event) => {
          const box = event.currentTarget;
          if (box.selectionStart === box.selectionEnd) {
            setAnchor(undefined);
            setCursor(box.selectionStart);
          }
        }}
      />
    </>
  );
}
