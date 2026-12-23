import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { resolveSetting, useDevicePreferences } from "@/features/settings";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import { useSoundPreferences } from "@/shared/lib/sound_preferences";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";

export function hostAlerts() {
  const state = useDevicePreferences.getState().state;
  const { agentFinished, agentNeedsInput } = useSoundPreferences.getState().value;
  const on = (id: string) => (state ? Boolean(resolveSetting(state, id).value) : true);
  return {
    sounds: on("agents.run_sounds"),
    agentFinished,
    agentNeedsInput,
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
    const stopSounds = useSoundPreferences.subscribe(push);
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
      stopSounds();
      stopQuiet();
      stopHost?.();
    };
  }, [accountId]);
  return null;
}
