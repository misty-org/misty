export { findStringMatches, type TextSearchOptions } from "@misty/core/search/textMatches";

export function highlightSupported(): boolean {
  return typeof CSS !== "undefined" && "highlights" in CSS && typeof Highlight !== "undefined";
}
