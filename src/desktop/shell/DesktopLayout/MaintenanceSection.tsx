// Adapted from T3's MaintenanceSettingsPanel and StorageCleanupSections
// (3230a8a3, MIT © 2026 T3 Tools Inc.). Inspection only for linked folders.
// Reuse the app's update, power and startup controls and their existing stores.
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
import { hasTauriInternals } from "@/shared/platform/tauri";
import { navigationKey, localPagePath, useNavigationOwner } from "./shell_modes";
import { useResourceChats } from "./resource_chat_rows";
import { workspacePath } from "./workbench/workspaces/catalog";
import { WorkspaceStorage } from "./WorkspaceStorage";

type OpenResource = SettingsContentProps["onOpenResource"];

function LocalActivity({
  account,
  scope,
  spaceId,
  open,
}: {
  account: string;
  scope: string;
  spaceId: string | null;
  open: OpenResource;
}) {
  const [revision, setRevision] = useState(0);
  const [snapshot, setSnapshot] = useState<{
    shells: number;
    tuis: number;
    detached: number;
  } | null>();
  const chats = useResourceChats(account, spaceId, (route) => open?.(route));
  useEffect(() => {
    let current = true;
    setSnapshot(undefined);
    // modeTabs is restricted by the calling window, account, profile and Space.
    // Never use the host-wide list or inspect terminal output, labels or paths.
    void terminalAPI
      .modeTabs(scope)
      .then((rows) => {
        if (!current) return;
        const live = rows.filter((row) => row.running);
        const tuis = live.filter((row) => row.id.startsWith("tui-"));
        setSnapshot({
          shells: live.filter((row) => row.id.startsWith("mode-terminal-")).length,
          tuis: tuis.length,
          detached: tuis.filter((row) => !row.shown).length,
        });
      })
      .catch(() => {
        if (current) setSnapshot(null);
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
          disabled: snapshot === undefined,
          onSelect: () => setRevision((n) => n + 1),
        }}
      >
        <Row
          label="Terminal sessions"
          description={
            snapshot === undefined
              ? undefined
              : snapshot === null
                ? "Session counts are unavailable."
                : `${snapshot.shells} ${snapshot.shells === 1 ? "shell" : "shells"}, ${snapshot.tuis} Herdr ${snapshot.tuis === 1 ? "client" : "clients"}, ${snapshot.detached} detached`
          }
        >
          {snapshot === undefined ? (
            <PaneLoading row label="Reading local sessions" />
          ) : (
            <Button
              variant="secondary"
              disabled={!open}
              onClick={() => open?.(localPagePath(spaceId, "terminal"))}
            >
              Open Terminal
            </Button>
          )}
        </Row>
        {spaceId && (
          <Row
            label="Active agent threads"
            description={
              chats.length === 1 ? "1 thread running here" : chats.length + " threads running here"
            }
          >
            <Button
              variant="secondary"
              disabled={!open}
              onClick={() => open?.(localPagePath(spaceId, "agent-threads"))}
            >
              View threads
            </Button>
          </Row>
        )}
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
            scope={scope}
            onOpen={(id) => open?.(workspacePath(spaceId, id))}
            empty={
              <Text tone="muted" wrap>
                No linked workspace folders are available in this window.
              </Text>
            }
          />
        </div>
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
    hasTauriInternals() &&
    account &&
    profile &&
    windowId &&
    (!id || (space?.id === id && (!space.is_personal || space.owner_user_id === account)));
  return (
    <>
      <Section title="App and provider updates">
        <UpdatesSection {...props} />
        <Row
          label="Provider versions"
          description="Check installed agent CLIs and review available updates."
        >
          <Button variant="secondary" onClick={() => openSettings("engines-clis")}>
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
          spaceId={id}
          account={account}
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
