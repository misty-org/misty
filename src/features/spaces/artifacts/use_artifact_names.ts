import { useEffect, useState } from "react";
import { spaceAgentsAPI } from "@/features/agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import type { ArtifactNames } from "./ArtifactDetails";

function useSpaceNames(spaceId: string) {
  const [agents, setAgents] = useState<Map<string, string>>(() => new Map());
  const [projects, setProjects] = useState<Map<string, string>>(() => new Map());
  useEffect(() => {
    let live = true;
    void spaceAgentsAPI.list(spaceId).then(
      (answer) => {
        if (live) setAgents(new Map(answer.agents.map((each) => [each.agent_id, each.agent_name])));
      },
      () => undefined,
    );
    void tasksAPI.projects(spaceId).then(
      (answer) => {
        if (live) setProjects(new Map(answer.projects.map((each) => [each.id, each.name])));
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [spaceId]);
  return { agents, projects };
}

export function useArtifactNames(spaceId: string): ArtifactNames {
  const { agents: agentNames, projects: projectNames } = useSpaceNames(spaceId);
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  useEffect(() => {
    if (!members)
      void useSpacesStore
        .getState()
        .loadMembers(spaceId)
        .catch(() => undefined);
  }, [members, spaceId]);
  return {
    agent: (id) => agentNames.get(id) ?? "",
    project: (id) => projectNames.get(id) ?? "",
    member: (id) => members?.find((member) => member.user_id === id)?.name ?? "",
  };
}
