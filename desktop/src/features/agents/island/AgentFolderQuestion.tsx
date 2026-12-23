import { useEffect, useState } from "react";
import { Button, notify } from "@misty/ui";
import { messageOf } from "@/features/agents/grants/folder_words";
import { StatusRow, StatusTable } from "@/features/agents/progress/StatusTable";
import type { FolderAnswer, FolderQuestion } from "@/features/files";
import { liveAgentName } from "@/shared/lib/live_agents_port";
import { answerFolderQuestion, folderQuestionText, useFolderQuestion } from "./folder_questions";

/** A second click meant for the last question must not answer the next one. */
const SETTLE = 500;

export function AgentFolderQuestion() {
  const question = useFolderQuestion((state) => state.question);
  return question ? <FolderQuestionCard key={question.id} question={question} /> : null;
}

function FolderQuestionCard({ question }: { question: FolderQuestion }) {
  const [settled, setSettled] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(true), SETTLE);
    return () => clearTimeout(timer);
  }, []);
  const name = liveAgentName(question.agentId) || "Your agent";
  const answer = (said: FolderAnswer) => {
    setBusy(true);
    void answerFolderQuestion(question.id, said)
      // The card may be gone by now, so the notice stands on its own.
      .catch((cause: unknown) =>
        notify({
          message: messageOf(cause, "Your answer couldn't be saved. Nothing was opened."),
          tone: "error",
        }),
      )
      .finally(() => setBusy(false));
  };
  const off = busy || !settled;
  return (
    <StatusTable
      label={`${name} asks for a folder`}
      actions={
        <>
          <Button disabled={off} onClick={() => answer("deny")}>
            Don't allow
          </Button>
          {question.once ? (
            <Button disabled={off} onClick={() => answer("once")}>
              Only this time
            </Button>
          ) : null}
          <Button variant="primary" disabled={off} onClick={() => answer("allow")}>
            Allow
          </Button>
        </>
      }
    >
      <StatusRow
        state="waiting"
        verb="Waiting for you"
        sub={
          <>
            <span className="block">{question.path}</span>
            <span className="block">
              {question.change ? "This lets it read them too. " : ""}
              {question.computer
                ? `Misty on ${question.computer} remembers your answer. Change it there in Settings, Files.`
                : "Misty remembers your answer. Change it in Settings, Files."}
            </span>
          </>
        }
      >
        {folderQuestionText(question, name)}
      </StatusRow>
    </StatusTable>
  );
}
