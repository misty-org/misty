import { needsDefaultEngine, openEngineSettings } from "@/features/agents/engines/engine_needed";
import { ErrorNotice } from "@/features/agents/conversations/ErrorNotice";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import {
  pauseLocalExecution,
  useLocalExecution,
} from "@/features/agents/runs/local-execution/local_execution_state";
import { continueQueuedLocalWork } from "@/features/agents/runs/local-execution/local_execution_followups";
import { Button, Surface, Text, ViewportLayer } from "@misty/ui";
import { AgentControlIsland } from "./AgentControlIsland";

import { TaskArtifacts } from "@/features/agents/artifacts/TaskArtifactList";

export function AgentExecutionSurface() {
  const execution = useLocalExecution((s) => s.execution);
  const agent = usePersonalAgentsStore((s) => s.agents.find((a) => a.id === execution?.agentId));
  const [active, setActive] = useState(0),
    [error, setError] = useState("");
  useEffect(() => {
    if (execution?.state === "finished")
      void continueQueuedLocalWork(execution.taskId).catch((e) => setError(String(e)));
  }, [execution?.taskId, execution?.state]);
  const viewport = useRef<HTMLDivElement>(null);
  useEffect(() => {
    setActive(0);
  }, [execution?.taskId]);
  useEffect(() => {
    if (!execution) return;
    const remove = getCurrentWindow().listen<{ id: string }>(
      "misty://agent-target",
      ({ payload }) => {
        const index = execution.views.indexOf(payload.id);
        if (index >= 0) setActive(index);
      },
    );
    return () => {
      void remove.then((fn) => fn());
    };
  }, [execution]);
  useEffect(() => {
    if (!execution || execution.autopilot) return;
    let disposed = false;
    const layout = async () => {
      const rect = viewport.current?.getBoundingClientRect();
      if (!rect) return;
      await invoke("browser_webviews_hide_all");
      if (disposed) return;
      const id = execution.views[active];
      if (!id) return;
      await invoke("browser_webview_set_bounds", {
        request: { id, x: rect.x, y: rect.y, width: rect.width, height: rect.height },
      });
      await invoke("browser_webview_show", { request: { id } });
      await invoke("browser_agent_set_locked", {
        request: { id },
        locked: execution.state === "running",
        agent: execution.agentId ?? null,
      });
    };
    void layout().catch((e) => setError(String(e)));
    const observer = new ResizeObserver(() => void layout().catch((e) => setError(String(e))));
    if (viewport.current) observer.observe(viewport.current);
    return () => {
      disposed = true;
      observer.disconnect();
    };
    // Re-lay out only when the task, its state, or its views change, not on every progress update.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [execution?.taskId, execution?.state, execution?.views.length, active]);
  const executionTaskId = execution?.taskId;
  useEffect(() => {
    if (!executionTaskId) return;
    const close = () => {
      void pauseLocalExecution();
    };
    window.addEventListener("pagehide", close);
    return () => window.removeEventListener("pagehide", close);
  }, [executionTaskId]);
  if (!execution || execution.autopilot) return <AgentControlIsland />;
  return (
    <>
      <ViewportLayer
        layer="agent-surface"
        role="region"
        className="flex flex-col"
        aria-label={`${agent?.name ?? "Agent"} workspace`}
      >
        <Surface tone="page" className="flex min-h-0 flex-1 flex-col">
          <Text bare as="div" tone="default" className="flex min-h-0 flex-1 flex-col">
            <div className="flex min-h-0 flex-1 pb-36">
              <div className="flex min-w-0 flex-1 flex-col">
                <div ref={viewport} className="min-h-0 flex-1">
                  <Text size="control" bare as="p" tone="muted" className="p-5">
                    {execution.views.length
                      ? "Browser workspace"
                      : "Working with native apps. Progress and results appear in chat."}
                  </Text>
                </div>
                <TaskArtifacts taskId={execution.taskId} />
                <nav
                  className="flex h-12 shrink-0 items-center gap-2 overflow-x-auto px-3"
                  aria-label="Task browser tabs"
                >
                  {execution.context.map((view, index) => (
                    <Button
                      key={view.id}
                      aria-pressed={active === index}
                      onClick={() => setActive(index)}
                    >
                      {view.title}
                    </Button>
                  ))}
                </nav>
              </div>
            </div>
            <ErrorNotice
              message={error}
              action={
                needsDefaultEngine(error)
                  ? { label: "Open engine settings", onSelect: openEngineSettings }
                  : undefined
              }
              onDismiss={() => setError("")}
            />
          </Text>
        </Surface>
      </ViewportLayer>
      <AgentControlIsland />
    </>
  );
}
