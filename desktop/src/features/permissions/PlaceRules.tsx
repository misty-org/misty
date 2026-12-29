import { SettingsSection } from "@misty/ui";
import type { DocumentPlace } from "@misty/work/permissions/page_rules";
import { PlaceRuleRows } from "./RuleRows";
import { usePermissionDocuments } from "./use_permission_documents";

/**
 * What agents may do with one channel, team, notebook, page or shared workspace. Private ones
 * aren't in the page's document: agents always ask there and never remember, so this shows nothing.
 */
export function PlaceRules({
  spaceId,
  kind,
  placeId,
}: {
  spaceId: string;
  kind: DocumentPlace["kind"];
  placeId: string;
}) {
  const { documents, change, remember } = usePermissionDocuments(spaceId);
  for (const document of documents ?? []) {
    const place = document.places.find((item) => item.kind === kind && item.id === placeId);
    if (!place) continue;
    return (
      <SettingsSection title="Agents">
        <PlaceRuleRows
          document={document}
          place={place}
          onEdit={(edit) => change(document.page, edit)}
          onRemember={remember}
        />
      </SettingsSection>
    );
  }
  return null;
}
