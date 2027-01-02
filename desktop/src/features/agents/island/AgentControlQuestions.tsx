import { lazy, Suspense, useEffect } from "react";
import { cn, Surface } from "@misty-ui/desktop";
import type { AskOfBot } from "./AgentActionQuestions";
import { listenForFolderQuestions, useFolderQuestion } from "./folderQuestions";
import { listenForActionQuestions, useFloatingQuestions } from "./actionQuestions";

const AgentActionQuestions = lazy(() =>
  import("./AgentActionQuestions").then((module) => ({ default: module.AgentActionQuestions })),
);
const AgentFolderQuestion = lazy(() =>
  import("./AgentFolderQuestion").then((module) => ({ default: module.AgentFolderQuestion })),
);

const islandClass = cn(
  "pointer-events-auto fixed inset-x-0 bottom-4 layer-workspace-overlay mx-auto flex flex-col gap-2",
  "w-[min(--spacing(140),calc(100dvw-var(--spacing)*8))] rounded-2xl p-2",
);

export function AgentControlQuestions({ ofBot }: { ofBot: AskOfBot }) {
  const questions = useFloatingQuestions().length;
  const folder = useFolderQuestion((state) => Boolean(state.question));
  useEffect(() => {
    listenForFolderQuestions();
    listenForActionQuestions();
  }, []);
  if (!questions && !folder) return null;
  return (
    <Suspense fallback={null}>
      <Surface
        as="aside"
        tone="card"
        edge="hairline"
        aria-label="Agent questions"
        className={islandClass}
      >
        <AgentActionQuestions ofBot={ofBot} />
        <AgentFolderQuestion />
      </Surface>
    </Suspense>
  );
}
