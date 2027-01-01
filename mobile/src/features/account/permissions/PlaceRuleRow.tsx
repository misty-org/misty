import type { MemoryPlaceKind } from "@misty/agent-kit/memory/memoryTypes";
import { GroupRow, RowGroup } from "@misty-ui/mobile";
import { ShieldCheck } from "lucide-react-native";
import { useEffect, useState } from "react";
import { usePermissions } from "@/state/permissionStore";
import { findPlaceRule, placeRuleSummary, type MatchedPlaceRule } from "./placeRules";
import { PlaceRuleSheet } from "./RuleRows";

export { findPlaceRule, placeRuleSummary, type MatchedPlaceRule };

/**
 * Inline row inside channel, team, or Library settings that opens place-level agent permissions.
 * Renders nothing for private channels, DMs, private teams, or private pages.
 */
export function PlaceRuleRow({
  spaceId,
  kind,
  placeId,
  fallbackPlaceId,
  grouped = true,
  line,
}: {
  spaceId: string;
  kind: MemoryPlaceKind;
  placeId: string;
  /** Optional parent place ID (e.g. a page's notebook) when the child inherits its switch. */
  fallbackPlaceId?: string;
  /** Wraps the row in its own `RowGroup` by default. Set false when inside an existing `RowGroup`. */
  grouped?: boolean;
  line?: string;
}) {
  const permits = usePermissions((state) => state.permits[spaceId]);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (spaceId) void usePermissions.getState().load(spaceId);
  }, [spaceId]);

  const match = findPlaceRule(permits, kind, placeId, fallbackPlaceId);
  if (!match) return null;

  const { permit, place, inherited } = match;
  const row = (
    <GroupRow
      icon={ShieldCheck}
      label="Agent permits"
      line={line ?? (inherited ? `Follows ${place.name}` : undefined)}
      value={placeRuleSummary(permit, place)}
      acts
      onPress={() => setOpen(true)}
    />
  );

  return (
    <>
      {grouped ? <RowGroup>{row}</RowGroup> : row}
      <PlaceRuleSheet
        spaceId={spaceId}
        permit={permit}
        place={open ? place : undefined}
        onEdit={(next) => void usePermissions.getState().change(spaceId, permit.page, next)}
        onClose={() => setOpen(false)}
      />
    </>
  );
}
