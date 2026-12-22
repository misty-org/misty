import { useEffect, useMemo } from "react";
import { notify, useTouch } from "@misty/ui";
import { useUserStore } from "@/features/account";
import { memberAgentsIn, useMemberAgents } from "@/features/spaces";
import { CallTranscriptPanel } from "./CallTranscriptPanel";
import { formatAgentTranscriptLine, type SummonableCallAgent } from "./call_transcript_actions";
import { useCallSession } from "./call_session_store";
import { subscribeCallTranscriptLines, useCallTranscriptStore } from "./call_transcript_store";

const EMPTY_LINES: never[] = [];

export function callTranscriptKey(where: {
  voiceSpaceId?: string;
  voiceChannelId?: string;
  title: string;
}): string {
  if (where.voiceSpaceId && where.voiceChannelId) {
    return `${where.voiceSpaceId}:${where.voiceChannelId}`;
  }
  return where.title || "call";
}

export function CallTranscriptDrawer() {
  const touch = useTouch();
  const where = useCallSession((state) => state.where);
  const open = useCallTranscriptStore((state) => state.open);
  const appendLine = useCallTranscriptStore((state) => state.appendLine);
  const currentUserId = useUserStore((state) => state.me?.id);
  const bySpace = useMemberAgents((state) => state.bySpace);

  const callKey = where ? callTranscriptKey(where) : "";
  const lines = useCallTranscriptStore((state) =>
    callKey ? (state.linesByCall[callKey] ?? EMPTY_LINES) : EMPTY_LINES,
  );

  useEffect(() => {
    if (!callKey) return;
    return subscribeCallTranscriptLines(callKey, (line) => {
      appendLine(callKey, line);
    });
  }, [callKey, appendLine]);

  const spaceId = where?.voiceSpaceId ?? "";
  const agents = useMemo<SummonableCallAgent[]>(() => {
    if (!spaceId) return [];
    return memberAgentsIn({ bySpace }, spaceId).map(({ userId, agent }) => ({
      id: agent.id,
      name: agent.name,
      owner_user_id: userId,
      space_id: spaceId,
      enabled: true,
    }));
  }, [bySpace, spaceId]);

  if (!open || !where) return null;

  const handleSummonAgent = (agentId: string) => {
    const picked = agents.find((agent) => agent.id === agentId);
    if (!picked || !currentUserId) return;
    appendLine(
      callKey,
      formatAgentTranscriptLine({
        agentId: picked.id,
        agentName: picked.name,
        ownerUserId: currentUserId,
        text: "Joined the call transcript (text only).",
      }),
    );
    notify({ message: `${picked.name} joined the call transcript.` });
  };

  return (
    <aside
      aria-label="Call transcript"
      className={`flex min-h-0 shrink-0 flex-col rounded-lg border border-edge bg-surface ${touch ? "w-full" : "w-80"}`}
    >
      <CallTranscriptPanel
        callTitle={where.title}
        spaceId={spaceId}
        currentUserId={currentUserId}
        lines={lines}
        agents={agents}
        onSummonAgent={handleSummonAgent}
      />
    </aside>
  );
}
