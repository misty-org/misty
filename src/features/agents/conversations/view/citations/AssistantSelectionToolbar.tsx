// Adapted from T3 Code apps/web/src/components/chat/AssistantSelectionToolbar.tsx
// at 3230a8a3. MIT © 2026 T3 Tools Inc. See NOTICE.
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useShortcutHandler } from "@/features/shortcuts";
import { MessagesSquare, Quote } from "lucide-react";
import { Button, FormatBar, FormatButton, Portal, withAlternateClick } from "@misty/ui";
import {
  captureAssistantTextSelection,
  citationSource,
  resolveAssistantCitationRange,
  type CitationSource,
} from "./assistant_selection";
import { citationTextLimit } from "./citation_text";
import {
  isSelectionRectVisible,
  observeSelectionActions,
  resolveSelectionToolbarMaxWidth,
  resolveSelectionToolbarPosition,
} from "./selection_actions";

type Clip = Pick<DOMRect, "left" | "right" | "top" | "bottom">;
interface SelectionTarget {
  source: HTMLElement;
  citation: CitationSource;
  viewport: HTMLElement;
  selection: Clip;
  bounds: Clip;
}

function visibleBounds(viewport: HTMLElement, element: HTMLElement): Clip {
  const clip = viewport.getBoundingClientRect();
  let { left, right, top, bottom } = clip;
  const dock = viewport.parentElement?.querySelector<HTMLElement>(".agent-compose-area");
  if (dock && dock.offsetHeight) bottom = Math.min(bottom, dock.getBoundingClientRect().top);
  for (
    let node: HTMLElement | null = element;
    node && node !== viewport;
    node = node.parentElement
  ) {
    const style = getComputedStyle(node);
    if (style.overflowX === "visible" && style.overflowY === "visible") continue;
    const rect = node.getBoundingClientRect();
    if (style.overflowX !== "visible") {
      left = Math.max(left, rect.left);
      right = Math.min(right, rect.right);
    }
    if (style.overflowY !== "visible") {
      top = Math.max(top, rect.top);
      bottom = Math.min(bottom, rect.bottom);
    }
  }
  return { left, right, top, bottom };
}

export function AssistantSelectionToolbar({
  root,
  onCite,
  onAskInSideChat,
}: {
  root: RefObject<HTMLElement | null>;
  onCite: (citation: CitationSource) => boolean;
  onAskInSideChat?: (text: string, alternate?: boolean) => boolean;
}) {
  const [target, setTarget] = useState<SelectionTarget | null>(null);
  const bar = useRef<HTMLDivElement>(null);
  const citeButton = useRef<HTMLButtonElement>(null);
  // Like the T3 toolbar, support a live response selection with the composer
  // still focused. Re-read the range in case selectionchange is pending.
  useShortcutHandler(
    "chat.citeSelection",
    ({ event }) => {
      const button = citeButton.current;
      if (
        !target ||
        !button ||
        button.disabled ||
        event.repeat ||
        event.isComposing ||
        event.keyCode === 229
      )
        return false;
      const { source, citation, viewport } = target;
      const doc = viewport.ownerDocument;
      const focus = doc.activeElement;
      if (
        event.target !== focus ||
        !source.isConnected ||
        !source.getClientRects().length ||
        viewport.closest("[hidden],[inert],[aria-hidden=true],[data-tab-kept]") ||
        (focus !== doc.body && !bar.current?.contains(focus) && !root.current?.contains(focus)) ||
        doc.querySelector(
          "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=menu],[role=alertdialog]",
        )
      )
        return false;
      const captured = captureAssistantTextSelection(viewport, doc.getSelection());
      if (
        !captured ||
        captured.source !== source ||
        captured.selector.text !== citation.selector.text ||
        captured.selector.start !== citation.selector.start ||
        captured.selector.end !== citation.selector.end ||
        citationSource(viewport, source, captured.selector)?.segment !== citation.segment
      )
        return false;
      button.click();
      return true;
    },
    () => !!target && !!citeButton.current && !citeButton.current.disabled,
  );
  const actions = useRef<ReturnType<typeof observeSelectionActions> | null>(null);
  useEffect(() => {
    const viewport = root.current?.querySelector<HTMLElement>(".agent-conversation-scroll");
    const view = viewport?.ownerDocument.defaultView;
    if (!viewport || !view) return;
    const doc = viewport.ownerDocument;
    const clear = () => setTarget(null);
    const read = () => {
      const selection = view.getSelection();
      if (
        !selection ||
        !viewport.contains(selection.anchorNode) ||
        !viewport.contains(selection.focusNode)
      )
        return clear();
      const captured = captureAssistantTextSelection(viewport, selection);
      if (!captured) return clear();
      const { source, selector, range } = captured;
      const citation = citationSource(viewport, source, selector);
      if (!citation || !range.getClientRects) return clear();
      const node = range.commonAncestorContainer;
      const parent = node.nodeType === 1 ? (node as HTMLElement) : node.parentElement;
      if (!parent) return clear();
      const bounds = visibleBounds(viewport, parent);
      const rect = Array.from(range.getClientRects()).find((line) =>
        isSelectionRectVisible(line, [bounds]),
      );
      if (!rect) return clear();
      setTarget({ source, citation, viewport, selection: rect, bounds });
    };
    const listener = observeSelectionActions({
      element: viewport,
      getActionElement: () => bar.current,
      onDismiss: clear,
      onSelection: read,
    });
    actions.current = listener;
    const moveFocus = (event: KeyboardEvent) => {
      const toolbar = bar.current;
      if (
        !toolbar ||
        event.defaultPrevented ||
        event.ctrlKey ||
        event.altKey ||
        event.metaKey ||
        event.isComposing
      )
        return;
      const inside = toolbar.contains(event.target as Node);
      const arrows = inside && (event.key === "ArrowLeft" || event.key === "ArrowRight");
      if (!arrows && event.key !== "Tab") return;
      // WebKit can skip buttons on Tab when Full Keyboard Access is off.
      // Move within this set explicitly but leave both ends open.
      const buttons = [...toolbar.querySelectorAll<HTMLButtonElement>("button:enabled")];
      const index = buttons.findIndex((button) => button === event.target);
      const backwards = arrows ? event.key === "ArrowLeft" : event.shiftKey;
      const next = buttons[index + (backwards ? -1 : 1)];
      if (!next) return;
      event.preventDefault();
      event.stopPropagation();
      next.focus({ preventScroll: true });
    };
    doc.addEventListener("keydown", moveFocus, true);
    doc.addEventListener("selectionchange", listener.selectionChanged);
    return () => {
      doc.removeEventListener("keydown", moveFocus, true);
      doc.removeEventListener("selectionchange", listener.selectionChanged);
      listener.dispose();
      actions.current = null;
    };
  }, [root]);
  useLayoutEffect(() => {
    const toolbar = bar.current;
    if (!target || !toolbar) return;
    const { selection, bounds, viewport } = target;
    const view = viewport.ownerDocument.defaultView!;
    const screen = { width: view.innerWidth, height: view.innerHeight };
    toolbar.style.maxWidth = resolveSelectionToolbarMaxWidth({ bounds, viewport: screen }) + "px";
    const { x, y } = resolveSelectionToolbarPosition({
      bounds,
      selection,
      anchorLeft: selection.left,
      size: toolbar.getBoundingClientRect(),
      viewport: screen,
    });
    toolbar.style.left = x + "px";
    toolbar.style.top = y + "px";
    if (typeof ResizeObserver === "undefined") return;
    const size = viewport.getBoundingClientRect();
    const observer = new ResizeObserver(() => {
      const next = viewport.getBoundingClientRect();
      if (next.width !== size.width || next.height !== size.height) setTarget(null);
    });
    observer.observe(viewport);
    return () => observer.disconnect();
  }, [target]);

  if (!target) return null;
  const { citation, source, viewport } = target;
  const tooLong = citation.selector.text.length > citationTextLimit;
  const apply = (stage: () => boolean) => {
    if (tooLong) return;
    const valid =
      source.isConnected &&
      source.getClientRects().length &&
      citationSource(viewport, source, citation.selector)?.messageId === citation.messageId &&
      resolveAssistantCitationRange(source, citation.selector);
    if (valid && !stage()) return;
    actions.current?.cancel();
    if (valid) viewport.ownerDocument.getSelection()?.removeAllRanges();
    setTarget(null);
  };
  const askSide = () => apply(() => !!onAskInSideChat?.(citation.selector.text));
  const alternateSide = () => apply(() => !!onAskInSideChat?.(citation.selector.text, true));
  return (
    <Portal container={viewport.ownerDocument.body}>
      <div
        ref={bar}
        className="fixed layer-popover"
        data-misty-layer-portal=""
        onPointerDown={(e) => e.preventDefault()}
      >
        <FormatBar label="Selection actions">
          <Button
            type="button"
            size="sm"
            ref={citeButton}
            icon={Quote}
            variant="quiet"
            disabled={tooLong}
            aria-label={tooLong ? "Selection is too long to cite" : "Cite selection in composer"}
            onClick={() => apply(() => onCite(citation))}
          >
            {tooLong ? "Shorten selection" : "Cite"}
          </Button>
          {!tooLong &&
            onAskInSideChat &&
            (target.bounds.right - target.bounds.left < 272 ? (
              <FormatButton
                label="Ask in side chat"
                onPress={askSide}
                onAlternatePress={alternateSide}
              >
                <MessagesSquare />
              </FormatButton>
            ) : (
              <Button
                type="button"
                size="sm"
                icon={MessagesSquare}
                variant="quiet"
                {...withAlternateClick(askSide, alternateSide)}
              >
                Ask in side chat
              </Button>
            ))}
        </FormatBar>
      </div>
    </Portal>
  );
}
