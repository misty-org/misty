import { useEffect } from "react";
import { spacesSnapshot, useSpacesDirectory } from "@/features/app-windows";
import type { AgentProfile } from "@/shared/schemas";
import { PaneLoading, SettingsRow, Text } from "@misty/ui";
import { usePersonalAgentsStore } from "./personal_agents_store";

export function useAgentHomeSpace(agent: Pick<AgentProfile, "id" | "space_id"> | undefined) {
  const spaces = useSpacesDirectory((state) => state.spaces);
  const saved = usePersonalAgentsStore(
    (state) => state.agents.find((item) => item.id === agent?.id)?.space_id,
  );
  useEffect(() => {
    if (!spacesSnapshot().spaces.length) void spacesSnapshot().load();
  }, []);
  if (!agent || !spaces.length) return null;
  const id = saved || agent.space_id || "";
  const space = spaces.find((item) => item.id === id);
  return {
    id,
    space,
    gone: !space,
    spaces,
  };
}

export function AgentSpaceRow({ agent }: { agent: AgentProfile }) {
  const home = useAgentHomeSpace(agent);
  return (
    <SettingsRow label="Space">
      {home ? (
        <Text tone="muted">{home.space?.name ?? "No Space"}</Text>
      ) : (
        <PaneLoading label="Loading the Space" row />
      )}
    </SettingsRow>
  );
}
