import { useState } from "react";
import { useCachedResource } from "@/api/cache/cached_resource";
import { disk } from "@/features/files";
import { ErrorState, PaneLoading, useNotice } from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { SwitchControl } from "@/features/settings/SettingsControls";

const deleteLine =
  "Off, agents move what they clean up to the trash for you to look over. " +
  "On, they may delete for good, and still ask every time.";

export function AgentDeleteSection() {
  const native = hasTauriInternals();
  const listing = useCachedResource(native ? "agents/agent-delete" : null, disk.agentDeleteOn, {
    persist: "device",
  });
  const on = listing.data ?? null;
  const loadFailed = listing.data === undefined && !listing.loading && Boolean(listing.error);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const change = async (allow: boolean) => {
    setWorking(true);
    setError("");
    try {
      await (allow ? disk.allowAgentDelete() : disk.stopAgentDelete());
      await listing.reload();
    } catch {
      setError("That couldn’t be changed. Try again.");
    } finally {
      setWorking(false);
    }
  };
  if (!native) return null;
  if (loadFailed)
    return (
      <ErrorState
        inline
        title="Couldn't read this permission"
        line="Something went wrong on this computer. Try again in a moment."
        action={{ label: "Try again", onClick: () => void listing.reload() }}
      />
    );
  if (on === null) return <PaneLoading label="Deleting files" inline />;
  return (
    <Row label="Let agents delete files" description={deleteLine}>
      <SwitchControl checked={on} disabled={working} onChange={(next) => void change(next)} />
    </Row>
  );
}
