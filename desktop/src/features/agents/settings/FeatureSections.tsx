import { useCachedResource } from "@api/cache/cachedResource";
import {
  agentsDeviceSnapshot,
  forgetFolder,
  shareFolder,
} from "@features/agents/personal/useAgentsStore";
import { shareFolderWarning } from "@features/agents/plans/AgentFolderMenu";
import { confirmAction } from "@shared/lib/confirmAction";
import { hasTauriInternals } from "@shared/platform/tauri";
import { Button, PaneLoading, useNotice } from "@misty-ui/desktop";
import { Plus } from "lucide-react";
import { useState } from "react";
import { AgentSitesSection } from "./AgentSitesSection";
import { DesktopSettingsRow as Row, useSettingsSectionAction } from "@features/settings";
import { AppActionsAskSection } from "./AppActionsAskSection";
import { TurnLimitsSection } from "./TurnLimitsSection";
export function AgentPermissionsSection() {
  return (
    <AgentSitesSection>
      <AppActionsAskSection />
      <TurnLimitsSection />
    </AgentSitesSection>
  );
}
export function AgentFoldersSection() {
  const native = hasTauriInternals();
  const snapshot = useCachedResource(
    native ? "agents/device-snapshot" : null,
    agentsDeviceSnapshot,
    { persist: "device" },
  );
  const scopes = snapshot.data?.scopes ?? [];
  const [actionError, setError] = useState("");
  const loadFailed = Boolean(snapshot.error) && !snapshot.refreshing;
  const error = actionError || (loadFailed ? "Shared folders could not be loaded. Try again." : "");
  const refresh = snapshot.reload;
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const share = async () => {
    if (!(await confirmAction(shareFolderWarning, "Share a folder"))) return;
    try {
      await shareFolder();
      await refresh();
    } catch (failure) {
      const text = typeof failure === "string" ? failure : "";
      setError(text && !text.includes("_") ? text : "That folder couldn’t be shared.");
    }
  };
  useSettingsSectionAction(
    native
      ? { label: "Share a folder", icon: Plus, showLabel: true, onSelect: () => void share() }
      : undefined,
  );
  if (!native) return null;
  if (snapshot.loading) return <PaneLoading label="Shared folders" inline />;
  return (
    <>
      {scopes.length ? null : <Row label="No shared folders">{null}</Row>}
      {scopes.map((s) => (
        <Row key={s.id} label={s.displayName}>
          <Button
            onClick={() =>
              void (async () => {
                if (
                  !(await confirmAction(
                    `Stop sharing “${s.displayName}” with agents? Its files stay on this device.`,
                    "Stop sharing",
                  ))
                )
                  return;
                try {
                  await forgetFolder(s.id);
                  await refresh();
                } catch {
                  setError("Folder access could not be removed. Try again.");
                }
              })()
            }
          >
            Stop sharing
          </Button>
        </Row>
      ))}
    </>
  );
}
