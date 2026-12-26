import { SettingsRow, SettingsSection, Switch } from "@misty/ui";
import type { MemoryPlaceKind } from "@misty/work/memory/memory_types";
import { usePermissionDocuments } from "./use_permission_documents";

const said: Record<MemoryPlaceKind, string> = {
  channel: "What people say here can become part of everyone's memory.",
  team: "Its tasks and comments can become part of everyone's memory.",
  page: "What it says can become part of everyone's memory.",
};

/**
 * Whether agents may learn from one channel, team or notebook. A private one is never read, so it
 * has no switch and this shows nothing.
 */
export function RememberSwitch({ spaceId, kind, placeId }: {
  spaceId: string;
  kind: MemoryPlaceKind;
  placeId: string;
}) {
  const { documents, remember } = usePermissionDocuments(spaceId);
  const place = documents
    ?.flatMap((document) => document.places)
    .find((item) => item.kind === kind && item.id === placeId);
  if (!place) return null;
  return (
    <SettingsSection title="Memory">
      <SettingsRow label="Agents can remember this" description={said[kind]}>
        <Switch
          aria-label="Agents can remember this"
          checked={place.remember}
          disabled={!place.can_change}
          onCheckedChange={(on) => remember(kind, placeId, on)}
        />
      </SettingsRow>
    </SettingsSection>
  );
}
