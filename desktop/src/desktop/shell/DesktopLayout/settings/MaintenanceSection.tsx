// Inspection only for linked folders. Reuse the app's update, power and startup controls and their
// existing stores.
import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { Button, PaneLoading, Text } from "@misty/ui";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection as Section,
  openSettings,
  ReopenSessionRows,
  LaunchOnLoginRow,
  type SettingsContentProps,
} from "@/features/settings";
import { UpdatesSection } from "@/features/updater";
import { KeepAwakeSection, terminalAPI } from "@/features/agents";
import { MenuBarSection, useSpaceWindowStore } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { hubSectionRoute } from "@/shared/lib/hub_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  globalScopeKey,
  navigationKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { workspaceThreadPath } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_thread";
import { WorkspaceStorage } from "./WorkspaceStorage";

type OpenResource = SettingsContentProps["onOpenResource"];

function LocalActivity({
  scope,
  workspaceScope,
  open,
}: {
  scope: string;
  workspaceScope: string;
  open: OpenResource;
}) {
  const [revision, setRevision] = useState(0);
  const [shells, setShells] = useState<number | null>();
  useEffect(() => {
    let current = true;
    setShells(undefined);
    // modeTabs is restricted by the calling window, account, profile and Space.
    // Never use the host-wide list or inspect terminal output, labels or paths.
    void terminalAPI
      .modeTabs(scope)
      .then((rows) => {
        if (!current) return;
        setShells(rows.filter((row) => row.running && row.id.startsWith("mode-terminal-")).length);
      })
      .catch(() => {
        if (current) setShells(null);
      });
    return () => {
      current = false;
    };
  }, [scope, revision]);
  return (
    <>
      <Section
        title="Local activity"
        description="Sessions in this window and Space on this computer."
        action={{
          label: "Refresh local activity",
          icon: RefreshCw,
          disabled: shells === undefined,
          onSelect: () => setRevision((n) => n + 1),
        }}
      >
        <Row
          label="Terminal sessions"
          description={
            shells === undefined
              ? undefined
              : shells === null
                ? "Session counts are unavailable."
                : `${shells} ${shells === 1 ? "shell" : "shells"}`
          }
        >
          {shells === undefined ? <PaneLoading row label="Reading local sessions" /> : null}
        </Row>
        <Row label="Host resources" description="Inspect CPU, memory and recent requests.">
          <Button
            variant="secondary"
            onClick={() => openSettings("diagnostics", "Resource history")}
          >
            Diagnostics
          </Button>
        </Row>
      </Section>
      <Section
        title="Disk usage"
        description="Scan linked workspace folders to see their size. Scans leave files and worktrees unchanged."
      >
        <div className="py-2" tabIndex={-1} data-setting-label="Workspace storage">
          <WorkspaceStorage
            scope={workspaceScope}
            onOpen={(id) => open?.(workspaceThreadPath(workspaceScope, id) ?? "/build")}
            empty={
              <Text tone="muted" wrap>
                No linked workspace folders are available in this window.
              </Text>
            }
          />
        </div>
        <Row
          label="Worktrees"
          description="Inspect all repository worktrees, configure automatic cleanup, or run Sweep."
        >
          <Button
            variant="secondary"
            onClick={() => openSettings("worktrees", "Managed worktrees")}
          >
            Manage worktrees
          </Button>
        </Row>
        <Row label="Website data" description="Review browser storage and cache controls.">
          <Button variant="secondary" onClick={() => openSettings("website-data")}>
            Review storage
          </Button>
        </Row>
      </Section>
    </>
  );
}

export function MaintenanceSection(props: SettingsContentProps) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((state) => state.identity.spaceId);
  const space = useWindowSpace();
  const scope = navigationKey(account, profile, windowId, id);
  const allowed =
    hasTauriInternals() && account && profile && windowId && (!id || space?.id === id);
  return (
    <>
      <Section title="App and provider updates">
        <UpdatesSection {...props} />
        <Row
          label="Provider versions"
          description="Check installed agent CLIs and review available updates."
        >
          <Button
            variant="secondary"
            onClick={() => props.onOpenResource?.(hubSectionRoute("engines-clis"))}
          >
            View engines
          </Button>
        </Row>
      </Section>
      <Section
        title="Background activity"
        description="Reopening a session restores your workspace. Running a command again requires your input."
      >
        <LaunchOnLoginRow {...props} />
        <MenuBarSection {...props} />
        <ReopenSessionRows {...props} />
        <KeepAwakeSection key={scope} />
      </Section>
      {allowed ? (
        <LocalActivity
          key={scope}
          scope={scope}
          workspaceScope={globalScopeKey(account, profile, windowId)}
          open={props.onOpenResource}
        />
      ) : (
        <Section title="Local activity">
          <Text tone="muted" wrap>
            Open a signed-in desktop window to inspect sessions and workspace storage.
          </Text>
        </Section>
      )}
    </>
  );
}
