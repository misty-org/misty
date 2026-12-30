import { useCallback, useState } from "react";
import { Text } from "@misty/ui";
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
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { WorktreeAutoCleanupSection } from "./WorktreeAutoCleanupSection";
import type { RepoWorktreeGroup } from "./worktree_inventory";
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
      <Section
        title="Managed worktrees"
        description="Inspect every linked worktree across your repositories, review pull request status, sweep safe checkouts, or remove selected folders."
      >
        {desktopReady ? (
          <div className="py-1">
            <WorktreeManagerPanel
              key={refreshTick}
              account={account}
              scope={scope}
              spaceId={spaceId}
              onOpenResource={props.onOpenResource}
              onGroupsLoaded={setGroups}
            />
          </div>
        ) : (
          <Text size="meta" tone="muted" wrap>
            Open a signed-in desktop window to manage repository worktrees and automatic cleanup.
          </Text>
        )}
      </Section>
    </>
  );
}
