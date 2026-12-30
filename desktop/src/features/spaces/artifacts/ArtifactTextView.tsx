import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  ArtifactHtmlPreview,
  CodeText,
  FindBar,
  FindRuler,
  Text,
  cn,
  notify,
  type ArtifactHtmlVersionOption,
} from "@misty/ui";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { ArtifactOutlineRail, extractTextHeadings } from "./ArtifactOutlineRail";
import type { ArtifactKind } from "./artifact_kinds";
import {
  OTHER_SURFACES,
  buildRanges,
  canHandleShortcut,
  clearHighlights,
  paintHighlights,
  revealRange,
  scrollerOf,
  selectionSeed,
} from "./artifact_text_dom";
import type { Artifact } from "./artifact_types";
import { useArtifactFindFields } from "./use_artifact_find_fields";
import { useArtifactTextHistory } from "./use_artifact_text_history";
import {
  artifactTextFindKey,
  getArtifactTextSession,
  openArtifactTextFind,
  useArtifactTextFindStore,
} from "./artifact_text_find_store";
import {
  findArtifactMatches,
  formatArtifactMatchCount,
  replaceAllArtifactMatches,
  replaceSingleArtifactMatch,
  type ArtifactFindOptions,
} from "./artifact_text_replace";

export function ArtifactTextView({
  artifact,
  version,
  kind,
  html,
  initialText,
  htmlOverlay,
  htmlVersions,
  onSelectVersion,
  onExportHtmlZip,
  onTextReady,
}: {
  artifact: Artifact;
  version: number;
  kind: ArtifactKind;
  html: boolean;
  initialText: string;
  htmlOverlay?: ReactNode;
  htmlVersions?: readonly ArtifactHtmlVersionOption[];
  onSelectVersion?(version: number): void;
  onExportHtmlZip?(files: Record<string, string>, baseName: string): void | Promise<void>;
  onTextReady?(text: string): void;
}) {
  const key = artifactTextFindKey(artifact.space_id, artifact.id);
  const session = useMemo(
    () => getArtifactTextSession(artifact.space_id, artifact.id),
    [artifact.id, artifact.space_id],
  );
  const canWrite = useSpaceCan(artifact.space_id, "artifacts.write");
  const editable = canWrite && version === artifact.current_version && !artifact.trashed_at;
  const open = useArtifactTextFindStore((state) => state.key === key);
  const request = useArtifactTextFindStore((state) => (state.key === key ? state.request : 0));

  const rootRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const findInputRef = useRef<HTMLInputElement>(null);
  const replaceInputRef = useRef<HTMLInputElement>(null);
  const { text, textRef, commitChange, undo, redo } = useArtifactTextHistory({
    artifact,
    version,
    session,
    editable,
    initialText,
    onTextReady,
  });
  const {
    query,
    setQuery,
    replacement,
    setReplacement,
    replacing,
    setReplacing,
    options,
    setOptions,
    current,
    setCurrent,
  } = useArtifactFindFields(session, editable);
  const [marks, setMarks] = useState<number[]>([]);
  const [box, setBox] = useState<{ top: number; height: number; right: number } | null>(null);

  const queryRef = useRef(query);
  queryRef.current = query;
  const rangesRef = useRef<Range[]>([]);
  const openerRef = useRef<HTMLElement | null>(null);
  const lastHandledRequestRef = useRef(0);

  useEffect(() => {
    if (!open) return;
    const isFreshRequest = request !== lastHandledRequestRef.current;
    lastHandledRequestRef.current = request;
    const state = useArtifactTextFindStore.getState();
    const seeded = state.seed || queryRef.current;
    if (isFreshRequest && state.seed) setQuery(state.seed);
    const wantReplace = (isFreshRequest ? state.replace : session.replacing) && editable;
    if (wantReplace) setReplacing(true);
    const restoreFocus = isFreshRequest
      ? wantReplace && seeded
        ? "replace"
        : "find"
      : session.focusField;
    if (!restoreFocus) return;
    const frame = requestAnimationFrame(() => {
      const target = restoreFocus === "replace" ? replaceInputRef.current : findInputRef.current;
      target?.focus();
      if (isFreshRequest) target?.select();
    });
    return () => cancelAnimationFrame(frame);
  }, [editable, open, request, session, setQuery, setReplacing]);

  useEffect(() => {
    if (!editable && replacing) setReplacing(false);
  }, [editable, replacing, setReplacing]);

  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing) return;
      const mod = event.metaKey || event.ctrlKey;
      if (!mod || event.shiftKey) return;
      const isFind = event.code === "KeyF";
      const isReplaceKey = event.code === "KeyH" && !event.altKey && editable;
      if (!isFind && !isReplaceKey) return;
      if (!canHandleShortcut(rootRef.current, event.target)) return;
      event.preventDefault();
      event.stopPropagation();
      if (!open) openerRef.current = document.activeElement as HTMLElement | null;
      const seed = selectionSeed(contentRef.current);
      openArtifactTextFind(
        artifact.space_id,
        artifact.id,
        isReplaceKey || (event.altKey && editable),
        seed,
      );
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [artifact.id, artifact.space_id, editable, open]);

  const found = useMemo(
    () => (open ? findArtifactMatches(text, query, options) : { matches: [], capped: false }),
    [open, options, query, text],
  );
  const { matches, capped, error } = found;

  useEffect(() => {
    if (!open || !matches.length) {
      setCurrent(0);
      return;
    }
    const targetOffset = session.nextOffset;
    if (targetOffset !== null) {
      session.nextOffset = null;
      const nextIdx = matches.findIndex((match) => match.start >= targetOffset);
      setCurrent(nextIdx >= 0 ? nextIdx : 0);
      return;
    }
    setCurrent((prev) => (prev >= matches.length ? 0 : Math.max(0, prev)));
  }, [matches, open, session, setCurrent]);

  const safeCurrent = matches.length ? Math.min(current, matches.length - 1) : 0;

  useEffect(() => {
    if (!open || !matches.length || !contentRef.current) {
      rangesRef.current = [];
      clearHighlights();
      setMarks([]);
      setBox(null);
      return;
    }
    const ranges = buildRanges(contentRef.current, matches);
    rangesRef.current = ranges;
    paintHighlights(ranges, safeCurrent);
    const scroller = scrollerOf(rootRef.current);
    const active = ranges[safeCurrent];
    revealRange(scroller, active);
    const anchor = rootRef.current?.offsetParent as HTMLElement | null;
    if (!scroller || !anchor || !ranges[0]?.getBoundingClientRect) {
      setMarks([]);
      setBox(null);
      return;
    }
    const outer = anchor.getBoundingClientRect();
    const inner = scroller.getBoundingClientRect();
    setBox({ top: inner.top - outer.top, height: inner.height, right: outer.right - inner.right });
    setMarks(
      ranges.map(
        (range) =>
          (range.getBoundingClientRect().top - inner.top + scroller.scrollTop) /
          Math.max(1, scroller.scrollHeight),
      ),
    );
  }, [matches, open, safeCurrent, text]);

  useEffect(() => clearHighlights, []);

  const step = useCallback(
    (delta: 1 | -1) => {
      if (!matches.length) return;
      const next = (safeCurrent + delta + matches.length) % matches.length;
      setCurrent(next);
      revealRange(scrollerOf(rootRef.current), rangesRef.current[next]);
    },
    [matches.length, safeCurrent, setCurrent],
  );

  const replaceOne = useCallback(() => {
    if (!editable || !matches.length) return;
    const target = matches[safeCurrent];
    if (!target) return;
    const { text: nextText, nextOffset } = replaceSingleArtifactMatch(
      textRef.current,
      target,
      replacement,
      options.regexp,
    );
    session.nextOffset = nextOffset;
    session.focusField =
      document.activeElement === replaceInputRef.current
        ? "replace"
        : document.activeElement === findInputRef.current
          ? "find"
          : session.focusField;
    commitChange(nextText);
  }, [commitChange, editable, matches, options.regexp, replacement, safeCurrent, session, textRef]);

  const replaceAll = useCallback(() => {
    if (!editable || !matches.length) return;
    const { text: nextText, replaced } = replaceAllArtifactMatches(
      textRef.current,
      matches,
      replacement,
      options.regexp,
    );
    if (!replaced) return;
    session.focusField =
      document.activeElement === replaceInputRef.current
        ? "replace"
        : document.activeElement === findInputRef.current
          ? "find"
          : session.focusField;
    commitChange(nextText);
    notify({
      message: `Replaced ${replaced} ${replaced === 1 ? "match" : "matches"}`,
      action: { label: "Undo", onSelect: () => void undo() },
    });
  }, [commitChange, editable, matches, options.regexp, replacement, session, textRef, undo]);

  const close = useCallback(() => {
    session.focusField = null;
    useArtifactTextFindStore.getState().close(artifact.space_id, artifact.id);
    openerRef.current?.focus();
    openerRef.current = null;
  }, [artifact.id, artifact.space_id, session]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing) return;
      const el = event.target instanceof Element ? event.target : null;
      if (el?.closest(OTHER_SURFACES)) return;
      if (
        el?.closest("[data-artifact-find]") &&
        el.closest("[data-artifact-find]") !== rootRef.current
      )
        return;
      const mod = event.metaKey || event.ctrlKey;
      if (event.key === "F3" || (mod && !event.altKey && event.code === "KeyG")) {
        event.preventDefault();
        event.stopPropagation();
        step(event.shiftKey ? -1 : 1);
      } else if (
        editable &&
        mod &&
        !event.altKey &&
        !el?.closest("input,textarea") &&
        event.code === "KeyZ"
      ) {
        if (event.shiftKey ? redo() : undo()) {
          event.preventDefault();
          event.stopPropagation();
        }
      } else if (
        editable &&
        event.ctrlKey &&
        !event.metaKey &&
        !event.altKey &&
        !event.shiftKey &&
        !el?.closest("input,textarea") &&
        event.code === "KeyY"
      ) {
        if (redo()) {
          event.preventDefault();
          event.stopPropagation();
        }
      } else if (
        event.key === "Escape" &&
        (!el || rootRef.current?.contains(el)) &&
        !el?.closest('input,textarea,[role="dialog"],[role="alertdialog"],[role="menu"]')
      ) {
        event.preventDefault();
        event.stopPropagation();
        close();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [close, editable, open, redo, step, undo]);

  const toggleOption = (field: keyof ArtifactFindOptions) => () =>
    setOptions((prev) => ({ ...prev, [field]: !prev[field] }));

  const onEnter =
    (run: (event: KeyboardEvent<HTMLInputElement>) => void) =>
    (event: KeyboardEvent<HTMLInputElement>) => {
      if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
      event.preventDefault();
      run(event);
    };

  const headings = useMemo(() => extractTextHeadings(text, html), [html, text]);
  // Keeps the marks beside the document instead of over it.
  const besideMarks = headings.length > 1 ? "ml-9" : undefined;

  const count = !query
    ? ""
    : (error ?? formatArtifactMatchCount(safeCurrent, matches.length, capped));

  return (
    <div ref={rootRef} data-artifact-find="" className="relative">
      <ArtifactOutlineRail headings={headings} text={text} isHtml={html} containerRef={rootRef} />
      {open ? (
        <>
          <FindBar
            floating
            label={editable ? "Find and replace in artifact" : "Find in artifact"}
            find={{
              value: query,
              onChange: (value) => {
                session.focusField = "find";
                setQuery(value);
                setCurrent(0);
              },
              inputRef: findInputRef,
              onKeyDown: onEnter((event) => step(event.shiftKey ? -1 : 1)),
            }}
            caseSensitive={options.caseSensitive}
            onCaseSensitive={toggleOption("caseSensitive")}
            wholeWord={options.wholeWord}
            onWholeWord={toggleOption("wholeWord")}
            regex={options.regexp}
            onRegex={toggleOption("regexp")}
            count={count}
            empty={Boolean(error) || (Boolean(query) && matches.length === 0)}
            canStep={matches.length > 0}
            onPrevious={() => step(-1)}
            onNext={() => step(1)}
            onClose={close}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing) return;
              const mod = event.metaKey || event.ctrlKey;
              if (event.key === "Escape") {
                event.preventDefault();
                event.stopPropagation();
                close();
              } else if (event.key === "F3" || (mod && !event.altKey && event.code === "KeyG")) {
                event.preventDefault();
                event.stopPropagation();
                step(event.shiftKey ? -1 : 1);
              } else if (
                editable &&
                mod &&
                !event.shiftKey &&
                ((event.code === "KeyH" && !event.altKey) ||
                  (event.code === "KeyF" && event.altKey))
              ) {
                event.preventDefault();
                event.stopPropagation();
                session.focusField = "replace";
                setReplacing(true);
                requestAnimationFrame(() => {
                  replaceInputRef.current?.focus();
                  replaceInputRef.current?.select();
                });
              } else if (mod && !event.altKey && !event.shiftKey && event.code === "KeyF") {
                event.preventDefault();
                event.stopPropagation();
                session.focusField = "find";
                findInputRef.current?.focus();
                findInputRef.current?.select();
              }
            }}
            replace={
              editable
                ? {
                    value: replacement,
                    onChange: (value) => {
                      session.focusField = "replace";
                      setReplacement(value);
                    },
                    inputRef: replaceInputRef,
                    onKeyDown: onEnter((event) =>
                      event.metaKey || event.ctrlKey ? replaceAll() : replaceOne(),
                    ),
                    open: replacing,
                    onToggle: () => setReplacing((was) => !was),
                    canReplace: matches.length > 0,
                    onReplace: replaceOne,
                    onReplaceAll: replaceAll,
                  }
                : undefined
            }
          />
          {box && marks.length ? <FindRuler marks={marks} current={safeCurrent} box={box} /> : null}
        </>
      ) : null}

      {html && !open ? (
        <div className={cn("relative", besideMarks)}>
          <ArtifactHtmlPreview
            name={artifact.name}
            text={text}
            defaultInteractive
            tall
            versions={htmlVersions}
            selectedVersion={version}
            onSelectVersion={onSelectVersion}
            onExportZip={onExportHtmlZip}
          />
          {htmlOverlay}
        </div>
      ) : (
        <div ref={contentRef} className={besideMarks}>
          {kind === "text" && !html ? (
            <Text size="meta" wrap className="whitespace-pre-wrap">
              {text}
            </Text>
          ) : (
            <CodeText>{text}</CodeText>
          )}
        </div>
      )}
    </div>
  );
}
