import { useMemo } from "react";

/** How long keys can still arrive behind the last cell's words, once the field was given the next ones. */
const late = 500;

/**
 * Sorts the keys of one field that goes from cell to cell. The next key can come before the field
 * shows the next cell, and then it arrives behind the words of the last one.
 */
export function sortKeys() {
  /** What the field can still hold of the cell it left: what it showed, or what it held when a key last came early. */
  let from: string[] = [];
  let to = "";
  /** What the field held when a key last came early. */
  let raw = "";
  let until = 0;
  return {
    /** The field leaves these words. */
    left(shown: string) {
      from = [raw, shown].filter(Boolean);
      to = raw = "";
      until = Infinity;
    },
    /** The words of the cell it goes to. */
    came(next: string) {
      to = next;
      until = Date.now() + late;
    },
    /** What the field says, for the cell it is on now. */
    read(text: string) {
      const last = Date.now() < until && !(to && text.startsWith(to)) && from.find((words) => text.length > words.length && text.startsWith(words));
      if (last) {
        raw = text;
        if (until < Infinity) until = Date.now() + late;
        return to + text.slice(last.length);
      }
      until = 0;
      raw = "";
      return text;
    },
  };
}

export const useSortedKeys = () => useMemo(sortKeys, []);
