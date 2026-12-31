import { useNotice } from "@misty-ui/desktop";
import { useEffect, useState } from "react";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { DesktopSettingsRow } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { setKeepAwakeForAgents } from "@/features/agents/runs/jobs/keepAwake";

export function KeepAwakeSection() {
  const [keepAwake, setKeepAwake] = useState<boolean | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    aiSurfaceAPI
      .settings()
      .then((result) => {
        if (!live) return;
        setKeepAwake(result.settings.keep_awake_for_agents ?? true);
      })
      .catch(() => live && setError("This setting couldn’t load."));
    return () => {
      live = false;
    };
  }, []);
  const changeKeepAwake = async (value: boolean) => {
    if (working) return;
    setWorking(true);
    setError("");
    try {
      const { settings } = await aiSurfaceAPI.updateKeepAwake(value);
      const next = settings.keep_awake_for_agents ?? value;
      setKeepAwake(next);
      setKeepAwakeForAgents(next);
    } catch {
      setError("The keep-awake preference could not be saved. Try again.");
    } finally {
      setWorking(false);
    }
  };
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  return (
    <DesktopSettingsRow
      label="Keep devices awake"
      description="While an agent works. The display can still turn off."
    >
      <SwitchControl
        checked={keepAwake ?? true}
        disabled={keepAwake === null || working}
        onChange={(value) => void changeKeepAwake(value)}
      />
    </DesktopSettingsRow>
  );
}
