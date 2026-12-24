import { createMatcher, type TextSearchOptions } from "@misty/work/search/text_matches";

export { findStringMatches, type TextSearchOptions } from "@misty/work/search/text_matches";

interface TextMatch {
  node: Text;
  start: number;
  end: number;
}

export function findTextMatches(
  root: Node,
  query: string,
  options: TextSearchOptions = {},
): TextMatch[] {
  const matcher = createMatcher(query, options);
  if (!matcher) return [];
  const doc = root.ownerDocument ?? (typeof document !== "undefined" ? document : null);
  if (!doc) return [];
  const matches: TextMatch[] = [];
  const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node = walker.nextNode();
  while (node) {
    const text = node.nodeValue ?? "";
    for (const { start, end } of matcher.exec(text)) {
      matches.push({ node: node as Text, start, end });
    }
    node = walker.nextNode();
  }
  return matches;
}

export function highlightSupported(): boolean {
  return typeof CSS !== "undefined" && "highlights" in CSS && typeof Highlight !== "undefined";
}

const SCROLL_MARGIN = 24;

export function scrollRangeIntoView(
  scrollEl: HTMLElement | null,
  range: Range | null | undefined,
  options: { scrollPadding?: boolean } = {},
): void {
  if (!scrollEl || !range) return;
  const rect = range.getBoundingClientRect();
  const box = scrollEl.getBoundingClientRect();
  const padding = options.scrollPadding
    ? Number.parseFloat(getComputedStyle(scrollEl).scrollPaddingTop) || 0
    : 0;
  const top = box.top + padding + SCROLL_MARGIN;
  if (rect.top < top) scrollEl.scrollTop += rect.top - top;
  else if (rect.bottom > box.bottom - SCROLL_MARGIN)
    scrollEl.scrollTop += rect.bottom - box.bottom + SCROLL_MARGIN;
}
