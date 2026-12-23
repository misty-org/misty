import { findStringMatches, type TextSearchOptions } from "./dom_text_search";

export interface FindMatch {
  range: Range;
  messageId: string;
  nth: number;
}

const skipped = 'time, [aria-hidden="true"], [role="toolbar"], .sr-only, [data-find-ignore]';
const blocks = "p, div, li, pre, h1, h2, h3, h4, h5, h6, blockquote, td, th, tr, button";

function textNodes(message: Element) {
  const walker = message.ownerDocument.createTreeWalker(message, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (!parent || !node.nodeValue || parent.closest(skipped)) continue;
    if (parent.checkVisibility && !parent.checkVisibility({ visibilityProperty: true })) continue;
    nodes.push(node as Text);
  }
  return nodes;
}

export function findMessageMatches(
  root: HTMLElement,
  query: string,
  options: TextSearchOptions,
): FindMatch[] {
  if (!query.trim()) return [];
  const found: FindMatch[] = [];
  for (const message of root.querySelectorAll("[data-message-id]")) {
    const starts: { node: Text; at: number }[] = [];
    let text = "";
    let block: Element | null = null;
    for (const node of textNodes(message)) {
      const next = node.parentElement!.closest(blocks);
      if (starts.length && next !== block) text += "\n";
      block = next;
      starts.push({ node, at: text.length });
      text += node.nodeValue;
    }
    const messageId = message.getAttribute("data-message-id")!;
    findStringMatches(text, query, options).forEach((match, nth) => {
      const from = starts.findLast((entry) => entry.at <= match.start);
      const to = starts.findLast((entry) => entry.at < match.end);
      if (!from || !to) return;
      const range = message.ownerDocument.createRange();
      range.setStart(from.node, Math.min(match.start - from.at, from.node.length));
      range.setEnd(to.node, Math.min(match.end - to.at, to.node.length));
      found.push({ range, messageId, nth });
    });
  }
  return found;
}
