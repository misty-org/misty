import type { SpaceMember } from "@/features/spaces/api/dto/entities";
import type { ChatComposerSuggestion } from "@/features/spaces/api/dto/space_chat";
import type { MentionableAgent } from "@/features/spaces/chat/use_space_message_spans_store";
import { useCallback, useMemo, useState } from "react";
import {
  kitOf,
  missingKit,
  missingKitLine,
  useComputerKit,
  useEnginesList,
  usePersonalAgentsStore,
} from "@/features/agents";

const MAX_SUGGESTIONS = 24;

function useAgentsNotReady() {
  const agents = usePersonalAgentsStore((state) => state.agents);
  const engines = useEnginesList().data;
  const here = useComputerKit();
  return useCallback(
    (agentId: string) => {
      const agent = agents.find((item) => item.id === agentId);
      if (!agent) return "";
      const engine = engines?.find((item) => item.id === agent.engine);
      if (agent.engine && engine && !engine.installed) return `${engine.name} isn't installed here`;
      if (!here) return "";
      const missing = missingKit(kitOf(agent), agent.engine ?? "", here);
      return missingKitLine(missing, here);
    },
    [agents, engines, here],
  );
}

export function useChatSuggestions(options: {
  spaceId: string;
  members: SpaceMember[];
  agents?: readonly MentionableAgent[];
  roles?: readonly { id: string; name: string; color: string }[];
  currentUserId: string | undefined;
}) {
  const { members, currentUserId } = options;
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const notReady = useAgentsNotReady();

  const suggestions = useMemo<ChatComposerSuggestion[]>(() => {
    const needle = query.trim().toLocaleLowerCase();
    const people: ChatComposerSuggestion[] = members
      .filter((member) => member.user_id !== currentUserId)
      .map((member) => ({
        kind: "member",
        id: member.user_id,
        label: member.name,
        detail: member.email,
      }));
    const agents: ChatComposerSuggestion[] = (options.agents ?? []).map((agent) => ({
      kind: "agent",
      id: agent.agent_id,
      label: agent.agent_name,
      detail: notReady(agent.agent_id),
    }));
    const roles: ChatComposerSuggestion[] = (options.roles ?? []).map((role) => ({
      kind: "role",
      id: role.id,
      label: role.name,
      detail: "Role",
      color: role.color,
    }));
    return [...people, ...roles, ...agents]
      .filter(
        (item) => !needle || `${item.label} ${item.detail}`.toLocaleLowerCase().includes(needle),
      )
      .slice(0, MAX_SUGGESTIONS);
  }, [currentUserId, members, options.agents, options.roles, query, notReady]);

  return {
    suggestions,
    open,
    setOpen,
    query,
    setQuery,
    activeIndex,
    setActiveIndex,
    openAt: (nextQuery = "") => {
      setQuery(nextQuery);
      setActiveIndex(0);
      setOpen(true);
    },
    close: () => {
      setOpen(false);
      setQuery("");
    },
  };
}

export type ChatSuggestionsState = ReturnType<typeof useChatSuggestions>;
