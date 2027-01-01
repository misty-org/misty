import type { TextSearchOptions } from "@misty/core/search/textMatches";
import { findTextMatches } from "@features/agents/conversations/view/navigation/domTextSearch";
import { highlightSupported } from "@features/agents/chat-find";

const HIGHLIGHT_ALL = "misty-md-search";
const HIGHLIGHT_CURRENT = "misty-md-search-current";

export function clearMarkdownSearchHighlights(): void {
  if (!highlightSupported()) return;
  CSS.highlights.delete(HIGHLIGHT_ALL);
  CSS.highlights.delete(HIGHLIGHT_CURRENT);
}

export function findMarkdownMatches(
  root: HTMLElement,
  query: string,
  options?: TextSearchOptions,
): Range[] {
  const doc = root.ownerDocument;
  return findTextMatches(root, query, options).map(({ node, start, end }) => {
    const range = doc.createRange();
    range.setStart(node, start);
    range.setEnd(node, end);
    return range;
  });
}

export function paintMarkdownSearchHighlights(ranges: Range[], currentIndex: number): void {
  clearMarkdownSearchHighlights();
  if (!highlightSupported()) return;
  const all: Range[] = [];
  const current: Range[] = [];
  ranges.forEach((range, index) => {
    (index === currentIndex ? current : all).push(range);
  });
  if (all.length > 0) CSS.highlights.set(HIGHLIGHT_ALL, new Highlight(...all));
  if (current.length > 0) {
    const highlight = new Highlight(...current);
    highlight.priority = 1;
    CSS.highlights.set(HIGHLIGHT_CURRENT, highlight);
  }
}
