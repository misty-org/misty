import { useNotice } from "@misty-ui/desktop";
import { useEffect, useState } from "react";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { DesktopSettingsRow } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";

export function PaymentsAskSection() {
  const [paymentsAsk, setPaymentsAsk] = useState<boolean | null>(null);
  const [appActionsAsk, setAppActionsAsk] = useState<boolean | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    aiSurfaceAPI
      .settings()
      .then((result) => {
        if (!live) return;
        setPaymentsAsk(result.settings.payments_ask ?? true);
        setAppActionsAsk(result.settings.app_actions_ask ?? false);
      })
      .catch(() => live && setError("This setting couldn’t load."));
    return () => {
      live = false;
    };
  }, []);
  const changePayments = async (value: boolean) => {
    if (working) return;
    setWorking(true);
    setError("");
    try {
      const { settings } = await aiSurfaceAPI.updatePaymentsAsk(value);
      setPaymentsAsk(settings.payments_ask ?? value);
    } catch {
      setError("This setting couldn’t be saved. Try again.");
    } finally {
      setWorking(false);
    }
  };
  const changeAppActions = async (value: boolean) => {
    if (working) return;
    setWorking(true);
    setError("");
    try {
      const { settings } = await aiSurfaceAPI.updateAppActionsAsk(value);
      setAppActionsAsk(settings.app_actions_ask ?? value);
    } catch {
      setError("This setting couldn’t be saved. Try again.");
    } finally {
      setWorking(false);
    }
  };
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  return (
    <>
      <DesktopSettingsRow label="Ask before paying" description="In every mode, Full access too.">
        <SwitchControl
          checked={paymentsAsk ?? true}
          disabled={paymentsAsk === null || working}
          onChange={(value) => void changePayments(value)}
        />
      </DesktopSettingsRow>
      <DesktopSettingsRow
        label="Ask before connected app actions"
        description="Confirm before an agent sends, posts, or modifies data in a connected app."
      >
        <SwitchControl
          checked={appActionsAsk ?? false}
          disabled={appActionsAsk === null || working}
          onChange={(value) => void changeAppActions(value)}
        />
      </DesktopSettingsRow>
    </>
  );
}
