import { useNotice } from "@misty/ui";
import { useEffect, useState } from "react";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { DesktopSettingsRow } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";

export function PaymentsAskSection() {
  const [paymentsAsk, setPaymentsAsk] = useState<boolean | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    aiSurfaceAPI
      .settings()
      .then((result) => live && setPaymentsAsk(result.settings.payments_ask ?? true))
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
      const { settings } = await aiSurfaceAPI.updatePaymentsAsk(value);
      setPaymentsAsk(settings.payments_ask ?? value);
    } catch {
      setError("This setting couldn’t be saved. Try again.");
    } finally {
      setWorking(false);
    }
  };
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  return (
    <DesktopSettingsRow label="Ask before paying" description="Even while a chat is in Auto.">
      <SwitchControl
        checked={paymentsAsk ?? true}
        disabled={paymentsAsk === null || working}
        onChange={(value) => void change(value)}
      />
    </DesktopSettingsRow>
  );
}
