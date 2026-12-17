// From Orca, Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import {
  includesComposedSearchText,
  toComposedSearchQuery,
} from "@/shared/lib/composed_path_search";

export const SOURCE_CONTROL_FILE_FILTER_QUERY_MAX_BYTES = 2 * 1024;

export type SourceControlFileFilterState = {
  normalizedFilter: string;
  tooLarge: boolean;
};

export type SourceControlPathEntry = {
  path: string;
};

export function isSourceControlFileFilterQueryTooLarge(
  query: string,
  maxBytes = SOURCE_CONTROL_FILE_FILTER_QUERY_MAX_BYTES,
): boolean {
  return query.length > maxBytes || new TextEncoder().encode(query).length > maxBytes;
}

export function getSourceControlFileFilterState(query: string): SourceControlFileFilterState {
  if (isSourceControlFileFilterQueryTooLarge(query)) {
    return { normalizedFilter: "", tooLarge: true };
  }
  const trimmed = query.trim();
  if (!trimmed) {
    return { normalizedFilter: "", tooLarge: false };
  }
  return { normalizedFilter: trimmed.toLowerCase(), tooLarge: false };
}

export function filterSourceControlPathEntries<T extends SourceControlPathEntry>(
  entries: T[],
  filter: SourceControlFileFilterState,
): T[] {
  if (filter.tooLarge) {
    return [];
  }
  if (!filter.normalizedFilter) {
    return entries;
  }
  const query = toComposedSearchQuery(filter.normalizedFilter);
  return entries.filter((entry) => includesComposedSearchText(entry.path.toLowerCase(), query));
}
