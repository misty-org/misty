import { useEffect } from "react";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { markRouteRead, recordNotification } from "@/features/notifications";
import {
  buildThreadPath,
  buildThreadRouteId,
  getBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";

const openRoute = () => activeLayoutView(useWorkspaceStore.getState().layout)?.route;

/** The thread the person has in front of them, which needs no notice. */
const threadInFront = () => (document.hasFocus() ? buildThreadRouteId(openRoute()) : undefined);

/** Puts it in the Inbox when a Build agent finishes or stops, and takes it as read once its thread is opened. */
export function useAgentNews(scope: string | undefined): void {
  useEffect(() => {
    if (!scope) return;
    return useWorkspaceStructuredSessionStore.subscribe((state, before) => {
      if (state.sessions === before.sessions) return;
      for (const [id, now] of Object.entries(state.sessions)) {
        const last = before.sessions[id];
        if (now === last || !last?.activeRunId || now.activeRunId) continue;
        const run = now.runs.find((item) => item.run.id === last.activeRunId);
        const failed = run?.status === "failed";
        if (!run || (!failed && run.status !== "completed")) continue;
        // It goes straight on with the next message.
        if (!failed && now.queue.length) continue;
        const thread = getBuildThread(scope, id);
        if (!thread || thread.archived || threadInFront() === id) continue;
        const agent = thread.engine ? engineDisplayName(thread.engine) : "The agent";
        recordNotification({
          dedupeKey: `agent-run:${run.run.id}`,
          severity: failed ? "failure" : "done",
          source: "agent",
          title: thread.title,
          body: failed ? now.error || `${agent} stopped` : `${agent} finished`,
          route: buildThreadPath(id),
          engine: thread.engine,
          playSound: false,
        });
      }
    });
  }, [scope]);

  useEffect(() => {
    const look = () => {
      const id = threadInFront();
      if (id) markRouteRead(buildThreadPath(id));
    };
    look();
    const stop = useWorkspaceStore.subscribe((state, before) => {
      if (state.layout !== before.layout) look();
    });
    window.addEventListener("focus", look);
    return () => {
      stop();
      window.removeEventListener("focus", look);
    };
  }, []);
}
