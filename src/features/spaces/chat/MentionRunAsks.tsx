import { useMemo } from "react";
import {
  EngineQuestionCard,
  itemsToProgress,
  questionWaiting,
  TurnApprovalCard,
  turnPhrase,
  turnView,
  useTurnItemsStore,
} from "@/features/agents";
import type { MentionRunAsks } from "./chat_agent_ports";

export function useMentionRunAsks(runIds: readonly string[]): MentionRunAsks {
  const byRun = useTurnItemsStore((state) => state.byRun);
  return useMemo(() => {
    const views = runIds.flatMap((runId) => {
      const view = turnView(byRun[runId]);
      return view ? [{ runId, view }] : [];
    });
    const approvals = views.flatMap(({ runId, view }) =>
      view.approvals.map((item) => ({ runId, item })),
    );
    const questions = views.flatMap(({ runId, view }) =>
      view.ended ? [] : view.questions.filter(questionWaiting).map((item) => ({ runId, item })),
    );
    const running = views.find(({ view }) => !view.ended)?.view;
    const phrase = running
      ? turnPhrase({
          progress: itemsToProgress(running.items),
          engine: running,
          writing: false,
        })
      : undefined;
    const count = approvals.length + questions.length;
    return {
      count,
      phrase: phrase && !phrase.talking && !phrase.waiting ? phrase.phrase : undefined,
      cards: count ? (
        <div className="my-3 grid gap-2.5">
          {approvals.map(({ runId, item }) => (
            <TurnApprovalCard key={item.id} runId={runId} item={item} />
          ))}
          {questions.map(({ runId, item }) => (
            <EngineQuestionCard key={item.id} runId={runId} item={item} />
          ))}
        </div>
      ) : null,
    };
  }, [byRun, runIds]);
}
