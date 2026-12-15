import { personPortrait } from "@/shared/lib/person_portrait";
import { useEffect, useMemo, useState } from "react";
import { useMistyStore, useAgentsNow, useTeammateAgents } from "@/features/agents";
import { useWindowSpace } from "@/features/spaces/components/space-row/use_window_space";
import { useSpaceItemCreator } from "@/features/spaces/overview/use_space_item_creator";
import { memberPicture } from "@/features/spaces/members/member_pictures";
import { useSpacesStore } from "./use_spaces_store";
import { sendAgentStatuses } from "./create_spaces_realtime_actions";
import { doingLabel, memberAgentsIn, useMemberAgents } from "./member_agents";

const REPEAT_EVERY = 30_000;

export function SpaceAgentsBroadcast() {
  const space = useWindowSpace();
  const spaceId = space?.id ?? "";
  const shared = Boolean(space?.is_shared);
  const { agents } = useAgentsNow();
  const person = useSpaceItemCreator(spaceId);
  const heard = useMemberAgents((state) => state.bySpace[spaceId]);
  const [faces, setFaces] = useState<Record<string, string | null>>({});
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const conversations = useMistyStore((state) => state.conversations);
  const statuses = useMemo(
    () => spaceAgentStatuses(agents, spaceId, conversations),
    [agents, spaceId, conversations],
  );
  const said = JSON.stringify(statuses);
  useEffect(() => {
    if (!spaceId || !shared) return;
    const send = () => sendAgentStatuses(spaceId, JSON.parse(said));
    send();
    const timer = window.setInterval(send, REPEAT_EVERY);
    return () => window.clearInterval(timer);
  }, [spaceId, shared, said]);
  useEffect(() => {
    const show = () =>
      useTeammateAgents.getState().show(
        memberAgentsIn({ bySpace: { [spaceId]: heard ?? {} } }, spaceId).map(
          ({ userId, agent }) => ({
            key: `${userId}:${agent.id}`,
            userId,
            agentId: agent.id,
            name: agent.name,
            owner: person(userId),
            ownerPicture:
              faces[userId] ??
              personPortrait(userId, members?.find((m) => m.user_id === userId)?.portrait_slot) ??
              undefined,
            state: agent.state,
            doing: doingLabel(agent.doing, agent.state),
            files: agent.state === "resting" ? [] : (agent.files ?? []),
          }),
        ),
      );
    show();
    const timer = window.setInterval(show, 20_000);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `person` is rebuilt every render
  }, [spaceId, heard, faces, members]);
  useEffect(() => {
    if (!spaceId || !shared || !members) return;
    let live = true;
    const owners = new Set(
      memberAgentsIn({ bySpace: { [spaceId]: heard ?? {} } }, spaceId).map(({ userId }) => userId),
    );
    for (const userId of owners) {
      if (userId in faces) continue;
      const version = members?.find((member) => member.user_id === userId)?.avatar_version ?? 0;
      void memberPicture(userId, version).then((url) => {
        if (live) setFaces((known) => (userId in known ? known : { ...known, [userId]: url }));
      });
    }
    return () => {
      live = false;
    };
  }, [spaceId, shared, heard, faces, members]);
  return null;
}

export function spaceAgentStatuses(
  agents: readonly {
    agent: { id: string; name: string };
    state: "working" | "needs-you" | "resting";
    doingCode: string;
    files: string[];
    conversationId: string;
  }[],
  spaceId: string,
  conversations: readonly { id: string; spaceId?: string }[],
) {
  const spaceOf = new Map(conversations.map((chat) => [chat.id, chat.spaceId]));
  return agents.slice(0, 12).map(({ agent, state, doingCode, files, conversationId }) => {
    const here = state !== "resting" && spaceOf.get(conversationId) === spaceId;
    return {
      id: agent.id,
      name: agent.name,
      state: here ? state : ("resting" as const),
      doing: here ? doingCode : "",
      ...(here && files.length ? { files: files.slice(0, 5) } : {}),
    };
  });
}
