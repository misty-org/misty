import type { MemoryPlaceKind } from "@misty/work/memory/memory_types";
import { placeKey, type DocumentPlace, type PermissionDocument } from "@misty/work/permissions/page_rules";

export type MatchedPlaceRule = {
  document: PermissionDocument;
  place: DocumentPlace;
  inherited: boolean;
};

/**
 * Finds the Space permission document and place entry for an open channel, team, or Library page.
 * Private places are never included by the server, so this returns `undefined` for them.
 */
export function findPlaceRule(
  documents: readonly PermissionDocument[] | undefined,
  kind: MemoryPlaceKind,
  placeId: string,
  fallbackPlaceId?: string,
): MatchedPlaceRule | undefined {
  if (!documents?.length) return undefined;
  for (const document of documents) {
    const direct = document.places.find((item) => item.kind === kind && item.id === placeId);
    if (direct) return { document, place: direct, inherited: false };
  }
  if (fallbackPlaceId && fallbackPlaceId !== placeId) {
    for (const document of documents) {
      const parent = document.places.find((item) => item.kind === kind && item.id === fallbackPlaceId);
      if (parent) return { document, place: parent, inherited: true };
    }
  }
  return undefined;
}

/** Short summary shown beside an inline Agent permissions row. */
export function placeRuleSummary(document: PermissionDocument, place: DocumentPlace): string {
  const key = placeKey(place.kind, place.id);
  if (document.rules.places[key]) return "Stricter";
  if (!place.remember) return "Not remembered";
  return "As the page";
}
