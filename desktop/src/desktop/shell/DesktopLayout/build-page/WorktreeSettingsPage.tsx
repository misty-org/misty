import { useCallback, useState } from "react";
import { RowGroupLabel, Text } from "@misty-ui/desktop";
import {
  DesktopSettingsSection as Section,
  WorktreesSection,
  type SettingsContentProps,
} from "@/features/settings";
import { useSpaceWindowStore } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { WorktreeAutoCleanupSection } from "./WorktreeAutoCleanupSection";
import type { RepoWorktreeGroup } from "./worktreeInventory";
import { WorktreeManagerPanel } from "./WorktreeManagerPanel";

export function WorktreesSettingsPage(props: SettingsContentProps) {
  const { account, profile, windowId } = useNavigationOwner();
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId);
  const scope = globalScopeKey(account, profile, windowId);
  const desktopReady = Boolean(hasTauriInternals() && account && profile && windowId);
  const [groups, setGroups] = useState<RepoWorktreeGroup[]>([]);
  const [refreshTick, setRefreshTick] = useState(0);

  const handleCleaned = useCallback(() => {
    setRefreshTick((n) => n + 1);
  }, []);

  return (
    <>
      <Section title="Worktrees">
        <WorktreesSection
          document={props.document}
          working={props.working}
          onSettingChange={props.onSettingChange}
        />
      </Section>
      {desktopReady ? (
        <WorktreeAutoCleanupSection
          account={account}
          scope={scope}
          groups={groups}
          onCleaned={handleCleaned}
        />
      ) : null}
      <section
        aria-label="Managed worktrees"
        data-settings-section="managed-worktrees"
        data-settings-title="Managed worktrees"
        data-setting-label="Managed worktrees"
        tabIndex={-1}
        className="grid min-w-0 gap-2 scroll-mt-4 outline-none"
      >
        <div className="grid min-w-0 gap-0.5">
          <RowGroupLabel title="Managed worktrees" />
          <Text as="p" size="meta" tone="muted" wrap className="px-0.5">
            Inspect every linked worktree across your repositories, review pull request status,
            sweep safe checkouts, or remove selected folders.
          </Text>
        </div>
        {desktopReady ? (
          <WorktreeManagerPanel
            key={refreshTick}
            account={account}
            scope={scope}
            spaceId={spaceId}
            onOpenResource={props.onOpenResource}
            onGroupsLoaded={setGroups}
          />
        ) : (
          <Text size="meta" tone="muted" wrap>
            Open a signed-in desktop window to manage repository worktrees and automatic cleanup.
          </Text>
        )}
      </section>
    </>
  );
}
