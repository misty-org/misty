import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { resolveSetting, useDevicePreferences } from "@/features/settings";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";

export function hostAlerts(): { sounds: boolean; notices: boolean } {
  const state = useDevicePreferences.getState().state;
  const on = (id: string) => (state ? Boolean(resolveSetting(state, id).value) : true);
  return {
    sounds: on("agents.run_sounds"),
    notices: !useDoNotDisturb.getState().value && on("agents.run_notifications"),
  };
}

export function HostAlerts() {
  const accountId = useAgentAccountId();
  useEffect(() => {
    if (!hasTauriInternals() || !accountId) return;
    let sent = "";
    const push = () => {
      const alerts = hostAlerts();
      const key = JSON.stringify(alerts);
      if (key === sent) return;
      sent = key;
      void invoke("host_alerts", alerts).catch(() => {
        sent = "";
      });
    };
    push();
    const stopPreferences = useDevicePreferences.subscribe(push);
    const stopQuiet = useDoNotDisturb.subscribe(push);
    let live = true;
    let stopHost: (() => void) | undefined;
    void listen("misty://host-connected", () => {
      sent = "";
      push();
    }).then((stop) => {
      if (live) stopHost = stop;
      else stop();
    });
    return () => {
      live = false;
      stopPreferences();
      stopQuiet();
      stopHost?.();
    };
  }, [accountId]);
  return null;
}
