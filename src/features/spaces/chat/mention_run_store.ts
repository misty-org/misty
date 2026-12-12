import { create } from "zustand";
import type { AgentInChannel } from "@/features/spaces/chat/hooks/use_agents_in_channel";

export interface MentionRun {
  runId: string;
  spaceId: string;
  agentId: string;
  agentName: string;
  messageId: string;
}

interface MentionRunsState {
  runs: Record<string, MentionRun>;
}

export const useMentionRuns = create<MentionRunsState>(() => ({ runs: {} }));

export function startMentionRun(run: MentionRun) {
  if (!run.runId) return;
  useMentionRuns.setState((state) => ({ runs: { ...state.runs, [run.runId]: run } }));
}

export function endMentionRun(runId: string) {
  useMentionRuns.setState((state) => {
    if (!state.runs[runId]) return state;
    const { [runId]: _ended, ...runs } = state.runs;
    return { runs };
  });
}

export interface WorkLine {
  entry: AgentInChannel;
  runIds: string[];
  onlyWhenAsked: boolean;
}

export function workLines(
  working: readonly AgentInChannel[],
  runs: readonly MentionRun[],
  me: string,
): WorkLine[] {
  const mine = me ? runs : [];
  const lines: WorkLine[] = working.map((entry) => ({
    entry,
    runIds:
      entry.userId === me
        ? mine.filter((run) => run.agentId === entry.agentId).map((run) => run.runId)
        : [],
    onlyWhenAsked: false,
  }));
  const shown = new Set(
    lines.filter((line) => line.runIds.length).map((line) => line.entry.agentId),
  );
  const rest = new Map<string, MentionRun[]>();
  for (const run of mine) {
    if (shown.has(run.agentId)) continue;
    rest.set(run.agentId, [...(rest.get(run.agentId) ?? []), run]);
  }
  for (const [agentId, agentRuns] of rest)
    lines.push({
      entry: {
        userId: me,
        agentId,
        name: agentRuns[0]!.agentName,
        status: { id: agentId, name: agentRuns[0]!.agentName, state: "working", doing: "" },
      },
      runIds: agentRuns.map((run) => run.runId),
      onlyWhenAsked: true,
    });
  return lines;
}
