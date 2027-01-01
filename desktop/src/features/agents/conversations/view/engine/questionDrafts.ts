import { useCallback, useMemo } from "react";
import { create } from "zustand";
import type { QuestionChoice } from "@misty/agent-kit/turns/questionAnswers";
import { questionWaiting } from "@misty/agent-kit/turns/turnView";
import { useTurnItemsStore } from "@features/agents/turns/turnItemsStore";

/** What a person has picked and typed for one request of an agent, and which question they are at. */
export interface QuestionDraft {
  runId: string;
  itemId: string;
  conversationId?: string;
  /** How many questions the request has. */
  count: number;
  choices: ReadonlyMap<string, QuestionChoice>;
  /** The question on screen, or null for all of them at once. */
  page: number | null;
  /** Put away to read the chat. */
  hidden: boolean;
}

// In this window's memory only. Going to another chat and back must not lose an answer half written.
const useQuestionDrafts = create<Record<string, QuestionDraft>>(() => ({}));

export const forgetQuestionDraft = (key: string) =>
  useQuestionDrafts.setState(({ [key]: _gone, ...rest }) => rest, true);

/** For tests, which ask the same thing again and again. */
export const forgetQuestionDrafts = () => useQuestionDrafts.setState({}, true);

export function useQuestionDraft(
  key: string,
  request: Pick<QuestionDraft, "runId" | "itemId" | "conversationId" | "count">,
  oneAtATime: boolean,
) {
  const { runId, itemId, conversationId, count } = request;
  const blank = useMemo<QuestionDraft>(
    () => ({
      runId,
      itemId,
      conversationId,
      count,
      choices: new Map(),
      page: oneAtATime ? 0 : null,
      hidden: false,
    }),
    [conversationId, count, itemId, oneAtATime, runId],
  );
  const draft = useQuestionDrafts((all) => all[key]) ?? blank;
  const change = useCallback(
    (next: (draft: QuestionDraft) => Partial<QuestionDraft>) =>
      useQuestionDrafts.setState((all) => {
        const current = all[key] ?? blank;
        return { [key]: { ...current, ...next(current) } };
      }),
    [blank, key],
  );
  return { draft, change };
}

/** The requests of one chat that were put away and still wait for an answer. */
export function useHiddenQuestions(conversationId: string | undefined) {
  const drafts = useQuestionDrafts();
  const runs = useTurnItemsStore((state) => state.byRun);
  return useMemo(
    () =>
      Object.entries(drafts)
        .filter(([, draft]) => {
          if (!draft.hidden || !conversationId || draft.conversationId !== conversationId)
            return false;
          const item = runs[draft.runId]?.items[draft.itemId];
          return item?.type === "input_request" && questionWaiting(item);
        })
        .map(([key, draft]) => ({ key, ...draft })),
    [conversationId, drafts, runs],
  );
}

/** Opens a request that was put away, where the chat has it. */
export function showQuestion(key: string) {
  useQuestionDrafts.setState((all) => (all[key] ? { [key]: { ...all[key], hidden: false } } : all));
  requestAnimationFrame(() => {
    for (const card of document.querySelectorAll<HTMLElement>("[data-question-request]"))
      if (card.dataset.questionRequest === key) card.scrollIntoView?.({ block: "center" });
  });
}
