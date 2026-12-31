import { useState } from "react";
import { History } from "lucide-react";
import { Button, Disclosure, SettingsRow, SettingsSection, Text } from "@misty-ui/desktop";
import type { DocumentPlace } from "@misty/work/permissions/pageRules";
import { PermissionHistoryDrawer } from "@/features/team-environment";
import type { TeamHistoryPage } from "@/features/team-environment";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { AutoPolicySection } from "./AutoPolicySection";
import { PlaceRuleRows } from "./RuleRows";
import { usePermissionDocuments } from "./usePermissionDocuments";

/**
 * What agents may do with one channel, team, notebook, page or shared workspace. Private ones
 * aren't in the page's document: agents always ask there and never remember, so this shows nothing.
 * For workspaces linked to a local repository folder, also exposes the repo `.misty/auto-policy.md`
 * editor in place.
 */
export function PlaceRules({
  spaceId,
  kind,
  placeId,
  repoFolder,
}: {
  spaceId: string;
  kind: DocumentPlace["kind"];
  placeId: string;
  /** Optional linked local repository path to edit `.misty/auto-policy.md` alongside place rules. */
  repoFolder?: string;
}) {
  const { documents, load, change, remember } = usePermissionDocuments(spaceId);
  const [historyOpen, setHistoryOpen] = useState(false);
  const native = hasTauriInternals();
  for (const document of documents ?? []) {
    const place = document.places.find((item) => item.kind === kind && item.id === placeId);
    if (!place) continue;
    const historyPage = document.page as TeamHistoryPage;
    return (
      <SettingsSection title="Agents">
        <PlaceRuleRows
          document={document}
          place={place}
          onEdit={(edit) => change(document.page, edit)}
          onRemember={remember}
        />
        {spaceId ? (
          <SettingsRow
            label="Version history"
            description="Inspect saved revisions of this Space page's permission rules or restore an earlier version."
          >
            <Button size="md" variant="quiet" onClick={() => setHistoryOpen(true)}>
              <History aria-hidden="true" />
              Version history
            </Button>
          </SettingsRow>
        ) : null}
        {kind === "workspace" && native ? (
          repoFolder ? (
            <Disclosure kind="row" title="Repository Auto policy (.misty/auto-policy.md)">
              <AutoPolicySection activeRepoFolder={repoFolder} includeDecisionLog={false} />
            </Disclosure>
          ) : (
            <SettingsRow
              label="Plain-word Auto rules"
              description="Repository restrictions in .misty/auto-policy.md layer with your personal Auto rules; stricter rules always win."
            >
              <Text size="caption" tone="muted">
                Per repo
              </Text>
            </SettingsRow>
          )
        ) : null}
        {spaceId ? (
          <PermissionHistoryDrawer
            spaceId={spaceId}
            open={historyOpen}
            onOpenChange={setHistoryOpen}
            lockedPage={historyPage}
            onRestored={() => void load()}
          />
        ) : null}
      </SettingsSection>
    );
  }
  return null;
}
