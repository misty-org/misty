export { findStringMatches, type TextSearchOptions } from "@misty/work/search/textMatches";

export function highlightSupported(): boolean {
  return typeof CSS !== "undefined" && "highlights" in CSS && typeof Highlight !== "undefined";
}
