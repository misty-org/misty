import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { resolveSetting, useDevicePreferences } from "@/features/settings";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import {
  severityEnabledForHost,
  useNotificationPreferences,
} from "@/shared/lib/notification_preferences";
import { setMasterAgentSoundsEnabled, useSoundPreferences } from "@/shared/lib/sound_preferences";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";

export function hostAlerts() {
  const state = useDevicePreferences.getState().state;
  const { agentFinished, agentNeedsInput, severitySounds } = useSoundPreferences.getState().value;
  const on = (id: string) => (state ? Boolean(resolveSetting(state, id).value) : true);
  const sounds = on("agents.run_sounds");
  setMasterAgentSoundsEnabled(sounds);
  return {
    sounds,
    agentFinished: agentFinished && severitySounds.done !== "none",
    agentNeedsInput: agentNeedsInput && severitySounds.needs_action !== "none",
    notices: !useDoNotDisturb.getState().value && on("agents.run_notifications"),
    notifyNeedsAction: severityEnabledForHost("needs_action"),
    notifyFailure: severityEnabledForHost("failure"),
    notifyDone: severityEnabledForHost("done"),
    notifyInfo: severityEnabledForHost("info"),
  };
}

/** Opens the chat of a system notice the person clicked. */
function useNoticeClicks() {
  const navigate = useNavigate();
  useEffect(() => {
    if (!hasTauriInternals()) return;
    const unlisten = getCurrentWebview().listen<{ route?: string }>(
      "misty://agent-run-notice-open",
      ({ payload }) => {
        if (typeof payload.route === "string" && /^\/(?!\/)/.test(payload.route))
          void navigate(payload.route);
      },
    );
    return () => void unlisten.then((stop) => stop());
  }, [navigate]);
}

export function HostAlerts() {
  const accountId = useAgentAccountId();
  useNoticeClicks();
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
    const stopSeverities = useNotificationPreferences.subscribe(push);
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
      stopSeverities();
      stopQuiet();
      stopHost?.();
    };
  }, [accountId]);
  return null;
}
