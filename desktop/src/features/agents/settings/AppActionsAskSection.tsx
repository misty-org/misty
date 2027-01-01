import { useNotice } from "@misty-ui/desktop";
import { useEffect, useState } from "react";
import { aiSurfaceAPI } from "@features/agents/runs/invocations/api";
import { DesktopSettingsRow } from "@features/settings";
import { SwitchControl } from "@features/settings/SettingsControls";

export function AppActionsAskSection() {
  const [asks, setAsks] = useState<boolean | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    aiSurfaceAPI
      .settings()
      .then((result) => live && setAsks(result.settings.app_actions_ask ?? false))
      .catch(() => live && setError("This setting couldn’t load."));
    return () => {
      live = false;
    };
  }, []);
  const change = async (value: boolean) => {
    if (working) return;
    setWorking(true);
    setError("");
    try {
      const { settings } = await aiSurfaceAPI.updateAppActionsAsk(value);
      setAsks(settings.app_actions_ask ?? value);
    } catch {
      setError("This setting couldn’t be saved. Try again.");
    } finally {
      setWorking(false);
    }
  };
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  return (
    <DesktopSettingsRow
      label="Ask before connected app actions"
      description="Confirm before an agent sends, posts, or modifies data in a connected app."
    >
      <SwitchControl
        checked={asks ?? false}
        disabled={asks === null || working}
        onChange={(value) => void change(value)}
      />
    </DesktopSettingsRow>
  );
}
