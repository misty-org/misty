import { useEffect } from "react";
import { LockedPane } from "@misty/ui";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { useAgentReadiness } from "@/features/agents/kit/AgentReadiness";
import { EngineNextStep } from "./EngineNextStep";

/**
 * Over an agent's chat while its engine isn't signed in: the chat is darkened and out of reach, and
 * one line says to sign in, with the button that does it. Put it last inside the chat's positioned pane.
 */
export function EngineSignInCover({ agent }: { agent: Parameters<typeof useAgentReadiness>[0] }) {
  const readiness = useAgentReadiness(agent);
  const { refresh } = readiness.view;
  const locked = readiness.engineHeld && readiness.state === "sign-in";
  /* Signing in happens in the browser: look again when the person comes back to Misty. */
  useEffect(() => {
    if (!locked) return;
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [locked, refresh]);
  if (!locked) return null;
  const name = ENGINE_NAMES[readiness.engine as EngineId] ?? readiness.engine;
  return (
    <LockedPane
      title={`You must sign in to ${name} to use this channel`}
      marks={["misty", `engine:${readiness.engine}`]}
    >
      <EngineNextStep
        engine={readiness.engine as EngineId}
        view={readiness.view}
        state={readiness.state}
        size="md"
      />
    </LockedPane>
  );
}
