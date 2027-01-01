import type { MemoryPlaceKind } from "@misty/agent-kit/memory/memoryTypes";
import { placeKey, type PermitPlace, type Permit } from "@misty/live/permissions/pageRules";

export type MatchedPlaceRule = {
  permit: Permit;
  place: PermitPlace;
  inherited: boolean;
};

/**
 * Finds the Space permit and place entry for an open channel, team, or Library page.
 * Private places are never included by the server, so this returns `undefined` for them.
 */
export function findPlaceRule(
  permits: readonly Permit[] | undefined,
  kind: MemoryPlaceKind,
  placeId: string,
  fallbackPlaceId?: string,
): MatchedPlaceRule | undefined {
  if (!permits?.length) return undefined;
  for (const permit of permits) {
    const direct = permit.places.find((item) => item.kind === kind && item.id === placeId);
    if (direct) return { permit, place: direct, inherited: false };
  }
  if (fallbackPlaceId && fallbackPlaceId !== placeId) {
    for (const permit of permits) {
      const parent = permit.places.find((item) => item.kind === kind && item.id === fallbackPlaceId);
      if (parent) return { permit, place: parent, inherited: true };
    }
  }
  return undefined;
}

/** Short summary shown beside an inline Agent permits row. */
export function placeRuleSummary(permit: Permit, place: PermitPlace): string {
  const key = placeKey(place.kind, place.id);
  if (permit.rules.places[key]) return "Stricter";
  if (!place.remember) return "Not remembered";
  return "As the page";
}
