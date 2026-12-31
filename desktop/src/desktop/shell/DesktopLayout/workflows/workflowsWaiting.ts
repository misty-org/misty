import { useMemo } from "react";
import type { LiveInboxItem } from "@/desktop/shell/DesktopLayout/inbox/inboxItems";
import { useList } from "./workflowLists";
import { workflowsPath } from "./workflowPaths";

const route = workflowsPath({ view: "chat" });

/** What the person's workflows need them for: questions, answers to send and starts that were missed. */
export function useWorkflowsWaiting(): readonly LiveInboxItem[] {
  const questions = useList("questions").items;
  const drafts = useList("drafts").items;
  const missed = useList("missed").items;
  return useMemo(
    () => [
      ...(questions ?? []).map(({ run, workflowName, question }) => ({
        id: `live-workflow:${run}:${question.key}`,
        severity: "needs_action" as const,
        title: question.message ? `${workflowName}: ${question.message}` : workflowName,
        detail: "Automations",
        route,
      })),
      ...(drafts ?? []).map((draft) => ({
        id: `live-draft:${draft.id}`,
        severity: "needs_action" as const,
        title: draft.title,
        detail: "Answer to send",
        route,
      })),
      ...(missed?.length
        ? [
            {
              id: "live-missed",
              severity: "needs_action" as const,
              title:
                missed.length === 1
                  ? `${missed[0]!.workflowName} missed a start`
                  : `${missed.length} missed starts`,
              detail: "Automations",
              route,
            },
          ]
        : []),
    ],
    [questions, drafts, missed],
  );
}
