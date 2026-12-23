import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { resolveSetting, useDevicePreferences } from "@/features/settings";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { runtimeAiAPI } from "@/features/agents/agents_runtime";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { liveAgentName, liveAgentsPort } from "@/shared/lib/live_agents_port";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import { RunNoticeTracker, noticeTitle, type RunNotice } from "@misty/work/runs/run_notices";

const RUN_NOTICES_SETTING = "agents.run_notifications";
const openEvent = "misty://agent-run-notice-open";

function noticesOn(): boolean {
  const state = useDevicePreferences.getState().state;
  if (useDoNotDisturb.getState().value) return false;
  return state ? Boolean(resolveSetting(state, RUN_NOTICES_SETTING).value) : true;
}

async function send(notice: RunNotice) {
  await invoke("agent_run_notify", {
    runId: notice.runId,
    kind: notice.kind,
    title: noticeTitle(liveAgentName(notice.agentId), notice.kind),
    body: "",
    route: liveAgentsPort.maybe()?.route(notice.agentId) ?? "",
  });
}

export function RunNotifier() {
  const accountId = useAgentAccountId();
  const navigate = useNavigate();

  useEffect(() => {
    if (!hasTauriInternals()) return;
    const unlisten = getCurrentWebview().listen<{ route?: string }>(openEvent, ({ payload }) => {
      if (typeof payload.route === "string" && /^\/(?!\/)/.test(payload.route))
        void navigate(payload.route);
    });
    return () => void unlisten.then((stop) => stop());
  }, [navigate]);

  useEffect(() => {
    if (!hasTauriInternals() || !accountId) return;
    let live = true;
    let timer: number | undefined;
    const tracker = new RunNoticeTracker();
    const refresh = () =>
      void Promise.resolve()
        .then(() => runtimeAiAPI.activity(""))
        .then((result) => {
          if (!live) return;
          const notices = tracker.update(result.entries);
          if (!notices.length || !noticesOn()) return;
          for (const notice of notices) void send(notice).catch(() => undefined);
        })
        .catch(() => undefined);
    refresh();
    const stop = watchAllRunEvents((runId, event) => {
      tracker.noteEvent(runId, event);
      if (timer !== undefined) return;
      timer = window.setTimeout(() => {
        timer = undefined;
        refresh();
      }, 500);
    });
    return () => {
      live = false;
      window.clearTimeout(timer);
      stop();
    };
  }, [accountId]);

  return null;
}
