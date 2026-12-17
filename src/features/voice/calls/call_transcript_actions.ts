export interface CallTranscriptLine {
  id: string;
  speakerId: string;
  speakerName: string;
  kind: "person" | "agent";
  agentId?: string;
  ownerUserId?: string;
  text: string;
  timestamp: number;
}

export interface SummonableCallAgent {
  id: string;
  name: string;
  enabled: boolean;
  system_managed?: boolean;
  space_id?: string | null;
  owner_user_id?: string | null;
}

export type CallTranscriptDraftKind = "task" | "doc" | "pr" | "worktree";

export interface CallTranscriptDraft {
  kind: CallTranscriptDraftKind;
  title: string;
  body: string;
  suggestedBranch?: string;
}

/**
 * Strictly owner-only agent summoning into call transcripts.
 * Agents participate in text/transcript only (no synthesized LiveKit voice audio in beta).
 */
export function filterSummonableCallAgents<T extends SummonableCallAgent>(
  agents: readonly T[],
  currentUserId: string | undefined,
  spaceId: string,
): T[] {
  if (!currentUserId || !spaceId) return [];
  return agents.filter(
    (agent) =>
      agent.enabled &&
      !agent.system_managed &&
      agent.space_id === spaceId &&
      agent.owner_user_id === currentUserId,
  );
}

export function formatAgentTranscriptLine(input: {
  agentId: string;
  agentName: string;
  ownerUserId: string;
  ownerName?: string;
  text: string;
  timestamp?: number;
}): CallTranscriptLine {
  const owner = input.ownerName?.trim();
  return {
    id: `tr-${crypto.randomUUID()}`,
    speakerId: input.ownerUserId,
    speakerName: owner ? `${input.agentName}, @${owner}'s agent` : input.agentName,
    kind: "agent",
    agentId: input.agentId,
    ownerUserId: input.ownerUserId,
    text: input.text.trim(),
    timestamp: input.timestamp ?? Date.now(),
  };
}

function slugifyBranch(raw: string): string {
  const slug = raw
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40);
  return `call/${slug || "follow-up"}`;
}

export function buildTranscriptArtifactDraft(
  kind: CallTranscriptDraftKind,
  input: {
    callTitle: string;
    lines: readonly CallTranscriptLine[];
    summary?: string;
  },
): CallTranscriptDraft {
  const cleanLines = input.lines.filter((line) => line.text.trim().length > 0);
  if (cleanLines.length === 0) {
    throw new Error("Add at least one transcript line before creating a follow-up.");
  }
  const titleBase = input.callTitle.trim() || "Call";
  const transcriptBody = cleanLines
    .map((line) => `- ${line.speakerName}: ${line.text.trim()}`)
    .join("\n");
  const summarySection = input.summary?.trim() ? `## Summary\n${input.summary.trim()}\n\n` : "";

  switch (kind) {
    case "task":
      return {
        kind,
        title: `Follow-up from ${titleBase}`,
        body: `${summarySection}## Transcript notes\n${transcriptBody}`,
      };
    case "doc":
      return {
        kind,
        title: `${titleBase} Notes`,
        body: `# ${titleBase} Notes\n\n${summarySection}## Transcript\n${transcriptBody}`,
      };
    case "pr":
      return {
        kind,
        title: `${titleBase}: implementation follow-up`,
        body: `${summarySection}## Context from call\n${transcriptBody}`,
        suggestedBranch: slugifyBranch(titleBase),
      };
    case "worktree":
      return {
        kind,
        title: `${titleBase} worktree`,
        body: `${summarySection}## Worktree brief\n${transcriptBody}`,
        suggestedBranch: slugifyBranch(titleBase),
      };
  }
}
