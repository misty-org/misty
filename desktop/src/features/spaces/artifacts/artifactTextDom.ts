import {
  FIND_CURRENT_HIGHLIGHT,
  FIND_MATCH_HIGHLIGHT,
  commitScrollPosition,
} from "@misty-ui/desktop";
import { highlightSupported } from "@features/agents/chat-find";
import type { ArtifactTextMatch } from "./artifactTextReplace";

const HIDDEN_ANCESTOR = '[hidden],[inert],[aria-hidden="true"],[data-tab-kept]';
export const OTHER_SURFACES =
  '.cm-editor,.xterm,[data-private-editor],[data-misty-editor],[data-chat-find-root],.n-root,[data-browser-shortcuts],[role="dialog"],[role="alertdialog"],[role="menu"]';
function visibleNode(node: HTMLElement | null): node is HTMLElement {
  return Boolean(
    node && node.isConnected && node.getClientRects().length > 0 && !node.closest(HIDDEN_ANCESTOR),
  );
}

export function selectionSeed(root: HTMLElement | null): string {
  const selection = window.getSelection();
  if (!root || !selection || selection.isCollapsed || !selection.rangeCount) return "";
  const range = selection.getRangeAt(0);
  if (!root.contains(range.commonAncestorContainer)) return "";
  const text = selection.toString().trim();
  return text && !text.includes("\n") && text.length <= 200 ? text : "";
}

export function scrollerOf(node: HTMLElement | null): HTMLElement | null {
  for (let el = node?.parentElement ?? null; el; el = el.parentElement) {
    if (/(auto|scroll)/.test(getComputedStyle(el).overflowY)) return el;
  }
  return null;
}

export function buildRanges(root: HTMLElement, matches: readonly ArtifactTextMatch[]): Range[] {
  if (!matches.length) return [];
  const doc = root.ownerDocument;
  const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const segments: { node: globalThis.Text; start: number; end: number }[] = [];
  let offset = 0;
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const value = node.nodeValue ?? "";
    if (!value.length) continue;
    segments.push({ node: node as globalThis.Text, start: offset, end: offset + value.length });
    offset += value.length;
  }
  if (!segments.length) return [];

  const ranges: Range[] = [];
  let segIdx = 0;
  for (const match of matches) {
    while (segIdx < segments.length && segments[segIdx]!.end <= match.start) segIdx++;
    const startSeg = segments[segIdx];
    if (!startSeg || startSeg.start > match.start) continue;
    let endIdx = segIdx;
    while (endIdx < segments.length && segments[endIdx]!.end < match.end) endIdx++;
    const endSeg = segments[endIdx];
    if (!endSeg) continue;
    const range = doc.createRange();
    range.setStart(startSeg.node, Math.min(match.start - startSeg.start, startSeg.node.length));
    range.setEnd(endSeg.node, Math.min(match.end - endSeg.start, endSeg.node.length));
    ranges.push(range);
  }
  return ranges;
}

export function clearHighlights() {
  if (!highlightSupported()) return;
  CSS.highlights.delete(FIND_MATCH_HIGHLIGHT);
  CSS.highlights.delete(FIND_CURRENT_HIGHLIGHT);
}

export function paintHighlights(ranges: readonly Range[], current: number) {
  clearHighlights();
  if (!highlightSupported() || !ranges.length) return;
  const rest = ranges.filter((_, index) => index !== current);
  if (rest.length) CSS.highlights.set(FIND_MATCH_HIGHLIGHT, new Highlight(...rest));
  const active = ranges[current];
  if (active) {
    const highlight = new Highlight(active);
    highlight.priority = 1;
    CSS.highlights.set(FIND_CURRENT_HIGHLIGHT, highlight);
  }
}

export function revealRange(scroller: HTMLElement | null, range: Range | undefined) {
  if (!scroller || !range || !range.getBoundingClientRect) return;
  const rect = range.getBoundingClientRect();
  const box = scroller.getBoundingClientRect();
  if (rect.top >= box.top + 80 && rect.bottom <= box.bottom - 120) return;
  scroller.scrollTop += rect.top - box.top - box.height / 3;
  commitScrollPosition(scroller);
}

export function canHandleShortcut(root: HTMLElement | null, target: EventTarget | null): boolean {
  if (!visibleNode(root)) return false;
  const el =
    target instanceof Element
      ? target
      : document.activeElement instanceof Element
        ? document.activeElement
        : null;
  if (el && root.contains(el)) return true;
  if (el?.closest(OTHER_SURFACES)) return false;
  if (el?.closest("[data-artifact-find]") && el.closest("[data-artifact-find]") !== root)
    return false;
  const myPane = root.closest("[data-workspace-pane]");
  if (myPane) {
    const targetPane = el?.closest("[data-workspace-pane]");
    if (targetPane && targetPane !== myPane) return false;
    if (!targetPane) {
      const focusedPane = document.querySelector('[data-workspace-pane][data-pane-focused="true"]');
      if (focusedPane && focusedPane !== myPane) return false;
    }
  }
  return true;
}
