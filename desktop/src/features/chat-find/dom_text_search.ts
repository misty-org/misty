export { findStringMatches, type TextSearchOptions } from "@misty/work/search/text_matches";

export function highlightSupported(): boolean {
  return typeof CSS !== "undefined" && "highlights" in CSS && typeof Highlight !== "undefined";
}
