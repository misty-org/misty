import { useEffect } from "react";
import { cn, Surface } from "@misty/ui";
import { AgentActionQuestions } from "./AgentActionQuestions";
import { AgentFolderQuestion } from "./AgentFolderQuestion";
import { listenForFolderQuestions, useFolderQuestion } from "./folder_questions";
import { listenForActionQuestions, useActionQuestions } from "./action_questions";

const islandClass = cn(
  "pointer-events-auto fixed inset-x-0 bottom-4 layer-workspace-overlay mx-auto flex flex-col gap-2",
  "w-[min(--spacing(140),calc(100dvw-var(--spacing)*8))] rounded-2xl p-2",
);

export function AgentControlQuestions() {
  const questions = useActionQuestions((state) => state.items).length;
  const folder = useFolderQuestion((state) => Boolean(state.question));
  useEffect(() => {
    listenForFolderQuestions();
    listenForActionQuestions();
  }, []);
  if (!questions && !folder) return null;
  return (
    <Surface
      as="aside"
      tone="card"
      edge="hairline"
      aria-label="Agent questions"
      className={islandClass}
    >
      <AgentActionQuestions />
      <AgentFolderQuestion />
    </Surface>
  );
}
