import { useMemo, useState } from "react";
import { Bot, FileText, GitBranch, GitPullRequest, ListTodo } from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  OptionSelect,
  SectionHeading,
  Text,
  notify,
} from "@misty/ui";
import {
  buildTranscriptArtifactDraft,
  filterSummonableCallAgents,
  type CallTranscriptDraft,
  type CallTranscriptDraftKind,
  type CallTranscriptLine,
  type SummonableCallAgent,
} from "./call_transcript_actions";

export function CallTranscriptPanel({
  callTitle,
  spaceId,
  currentUserId,
  lines,
  agents,
  onSummonAgent,
  onExportDraft,
}: {
  callTitle: string;
  spaceId: string;
  currentUserId: string | undefined;
  lines: readonly CallTranscriptLine[];
  agents: readonly SummonableCallAgent[];
  onSummonAgent?(agentId: string): void;
  onExportDraft?(draft: CallTranscriptDraft): void;
}) {
  const summonable = useMemo(
    () => filterSummonableCallAgents(agents, currentUserId, spaceId),
    [agents, currentUserId, spaceId],
  );
  const [selectedAgentId, setSelectedAgentId] = useState("");
  const activeAgentId =
    summonable.find((a) => a.id === selectedAgentId)?.id ?? summonable[0]?.id ?? "";

  const exportAs = async (kind: CallTranscriptDraftKind) => {
    try {
      const draft = buildTranscriptArtifactDraft(kind, { callTitle, lines });
      if (onExportDraft) {
        onExportDraft(draft);
        return;
      }
      await navigator.clipboard.writeText(`${draft.title}\n\n${draft.body}`);
      notify({ message: `Copied ${kind} draft from call transcript.` });
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : "Could not export call transcript.",
      });
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 p-3">
      <SectionHeading title="Call transcript" />
      <Text size="meta" tone="muted">
        Agents join call transcripts in text only (no voice audio in beta).
      </Text>

      <div className="flex items-center gap-2">
        <div className="min-w-0 flex-1">
          <OptionSelect
            aria-label="Summon your agent"
            value={activeAgentId}
            disabled={summonable.length === 0}
            options={
              summonable.length > 0
                ? summonable.map((a) => ({ value: a.id, label: a.name }))
                : [{ value: "", label: "No owned agents in this Space" }]
            }
            onValueChange={setSelectedAgentId}
          />
        </div>
        <Button
          size="sm"
          variant="secondary"
          disabled={!activeAgentId || !onSummonAgent}
          onClick={() => activeAgentId && onSummonAgent?.(activeAgentId)}
        >
          <Bot />
          Summon agent
        </Button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto rounded-lg border border-edge p-2.5">
        {lines.length === 0 ? (
          <EmptyState
            title="No transcript lines yet"
            line="Live captions and badged agent notes appear here during and after the call."
          />
        ) : (
          lines.map((line) => (
            <div key={line.id} className="flex flex-col gap-0.5">
              <div className="flex items-center gap-1.5">
                <Text size="meta" weight="medium">
                  {line.speakerName}
                </Text>
                {line.kind === "agent" && <Badge tone="blue">Agent</Badge>}
              </div>
              <Text size="body" wrap>
                {line.text}
              </Text>
            </div>
          ))
        )}
      </div>

      <div className="grid grid-cols-2 gap-1.5">
        <Button
          size="sm"
          variant="secondary"
          disabled={lines.length === 0}
          onClick={() => void exportAs("task")}
        >
          <ListTodo />
          To task
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={lines.length === 0}
          onClick={() => void exportAs("doc")}
        >
          <FileText />
          To doc
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={lines.length === 0}
          onClick={() => void exportAs("pr")}
        >
          <GitPullRequest />
          To PR
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={lines.length === 0}
          onClick={() => void exportAs("worktree")}
        >
          <GitBranch />
          To worktree
        </Button>
      </div>
    </div>
  );
}
