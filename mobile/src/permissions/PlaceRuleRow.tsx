import type { MemoryPlaceKind } from "@misty/work/memory/memory_types";
import { GroupRow, RowGroup } from "@misty/ui-native";
import { ShieldCheck } from "lucide-react-native";
import { useEffect, useState } from "react";
import { usePermissions } from "@/model/permission_store";
import { findPlaceRule, placeRuleSummary, type MatchedPlaceRule } from "./place_rules";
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
  const documents = usePermissions((state) => state.documents[spaceId]);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (spaceId) void usePermissions.getState().load(spaceId);
  }, [spaceId]);

  const match = findPlaceRule(documents, kind, placeId, fallbackPlaceId);
  if (!match) return null;

  const { document, place, inherited } = match;
  const row = (
    <GroupRow
      icon={ShieldCheck}
      label="Agent permissions"
      line={line ?? (inherited ? `Follows ${place.name}` : undefined)}
      value={placeRuleSummary(document, place)}
      acts
      onPress={() => setOpen(true)}
    />
  );

  return (
    <>
      {grouped ? <RowGroup>{row}</RowGroup> : row}
      <PlaceRuleSheet
        spaceId={spaceId}
        document={document}
        place={open ? place : undefined}
        onEdit={(next) => void usePermissions.getState().change(spaceId, document.page, next)}
        onClose={() => setOpen(false)}
      />
    </>
  );
}
