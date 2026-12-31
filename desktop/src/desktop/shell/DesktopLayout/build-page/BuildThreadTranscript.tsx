import { useMemo, type ComponentProps } from "react";
import { ErrorState, PaneLoading } from "@misty-ui/desktop";
import {
  AgentConversationTranscript,
  ProjectFolder,
  ReviewDraftProvider,
  TurnAnswersContext,
  useShowAllSteps,
  type TurnAnswers,
  MessageTurnActionsProvider,
} from "@/features/agents/transcript";
import type { BuildThread } from "./buildThreads";
import type { useTurnMessageActions } from "./workspaces/UseChatReply";
import type { useWorkspaceStructuredSession } from "./workspaces/useWorkspaceStructuredSession";
import { BuildThreadWelcome } from "./BuildThreadWelcome";
import type { TerminalAgentId } from "@/features/agents";
import type { workspaceAgentProfile } from "./workspaces/workspaceAgentProfile";

type TranscriptView = ComponentProps<typeof AgentConversationTranscript>["view"];

/** A thread's messages, or what stands in their place while there are none. */
export function BuildThreadTranscript({
  thread,
  folder,
  folderName,
  branch,
  engine,
  engineLabel,
  profile,
  structured,
  turnActions,
  setDraft,
  onDraftAdded,
  view,
}: {
  thread: BuildThread;
  folder?: string;
  folderName: string;
  branch?: string;
  engine?: TerminalAgentId;
  engineLabel: string;
  profile: ReturnType<typeof workspaceAgentProfile>;
  structured: ReturnType<typeof useWorkspaceStructuredSession>;
  turnActions: ReturnType<typeof useTurnMessageActions>;
  setDraft: ComponentProps<typeof ReviewDraftProvider>["setDraft"];
  onDraftAdded(): void;
  view: Omit<TranscriptView, "personal" | "conversation" | "agent" | "working" | "showAllSteps">;
}) {
  const { showAllSteps } = useShowAllSteps(thread.id);
  const answerApproval = structured.answerApproval;
  const structuredQuestions = structured.questions;
  const turnAnswers = useMemo<TurnAnswers>(
    () => ({
      mayAnswer: () => true,
      answer: (runId, requestId, decision) => answerApproval(runId, requestId, decision),
      notesInComposer: false,
      ...structuredQuestions,
    }),
    [answerApproval, structuredQuestions],
  );

  return (
    <ProjectFolder value={folder}>
      <TurnAnswersContext.Provider value={turnAnswers}>
        <MessageTurnActionsProvider value={turnActions}>
          <ReviewDraftProvider setDraft={setDraft} onDraftAdded={onDraftAdded}>
            <AgentConversationTranscript
              showCreate={false}
              onCreate={() => {}}
              emptyContent={
                structured.loading && thread.started ? (
                  <PaneLoading label="Loading conversation" />
                ) : structured.problem ? (
                  <ErrorState
                    title="Couldn’t load this thread"
                    line="Check your connection, then try again."
                    action={{ label: "Try again", onClick: structured.reload }}
                  />
                ) : engine ? (
                  <BuildThreadWelcome
                    profile={profile}
                    folderName={folderName}
                    branch={branch}
                    engineLabel={engineLabel}
                    fresh={!thread.started && structured.runs.length === 0}
                  />
                ) : null
              }
              view={{
                personal: true,
                conversation: structured.conversation,
                agent: profile,
                working: structured.working,
                ...view,
                showAllSteps,
              }}
            />
          </ReviewDraftProvider>
        </MessageTurnActionsProvider>
      </TurnAnswersContext.Provider>
    </ProjectFolder>
  );
}
