import { useEffect } from "react";
import { LockedPane } from "@misty/ui";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { useAgentReadiness } from "@/features/agents/kit/AgentReadiness";
import { EngineNextStep } from "@/features/agents/engines/EngineNextStep";
import { channelLock, channelLockMarks, channelLockTitle } from "./channel_requirements";

const engineName = (engine: string) => ENGINE_NAMES[engine as EngineId] ?? engine;

export function ChannelLock({
  agent,
  projectMember,
  projectName,
}: {
  agent: Parameters<typeof useAgentReadiness>[0];
  projectMember?: boolean;
  projectName?: string;
}) {
  const readiness = useAgentReadiness(agent);
  const { refresh } = readiness.view;
  const reason = channelLock({
    engine: readiness.engine,
    engineState: readiness.state,
    projectMember,
    projectName,
  });
  const locked = Boolean(reason);
  useEffect(() => {
    if (!locked) return;
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [locked, refresh]);
  if (!reason) return null;
  if (reason.kind === "project")
    return (
      <LockedPane
        title={channelLockTitle(reason, engineName(reason.engine))}
        marks={channelLockMarks(reason)}
      />
    );
  return (
    <LockedPane
      title={channelLockTitle(reason, engineName(reason.engine))}
      marks={channelLockMarks(reason)}
    >
      <EngineNextStep
        engine={reason.engine as EngineId}
        view={readiness.view}
        state={readiness.state}
        size="md"
      />
    </LockedPane>
  );
}
