import type { AgentQuestionAnswer, AgentQuestionSet } from "@misty/work/plans/plan_types";
import { nowText, type ConversationState, type StoredQuestionSet } from "./conversation_state";
import { RunStateError } from "./documents";

const maxQuestions = 4;
const maxQuestionOptions = 4;
const questionWaitMs = 45_000;
const questionTtlMs = 7 * 24 * 60 * 60 * 1000;
const keepSets = 20;

const runes = (value: string) => [...value].length;
const invalid = () => new RunStateError("invalid");

type Question = AgentQuestionSet["questions"][number];

function normalizeQuestions(questions: Question[]): Question[] {
  if (questions.length < 1 || questions.length > maxQuestions) throw invalid();
  return questions.map((question) => {
    const header = question.header.trim();
    const text = question.question.trim();
    if (!header || runes(header) > 24 || !text || runes(text) > 500) throw invalid();
    if (question.options.length < 2 || question.options.length > maxQuestionOptions)
      throw invalid();
    const seen = new Set<string>();
    const options = question.options.map((option) => {
      const label = option.label.trim();
      const description = option.description?.trim() ?? "";
      const key = label.toLowerCase();
      if (
        !label ||
        runes(label) > 80 ||
        runes(description) > 300 ||
        seen.has(key) ||
        key === "other"
      )
        throw invalid();
      seen.add(key);
      return description ? { label, description } : { label };
    });
    return { header, question: text, multiSelect: Boolean(question.multiSelect), options };
  });
}

export function validateAnswers(
  questions: Question[],
  answers: AgentQuestionAnswer[],
): AgentQuestionAnswer[] {
  if (answers.length !== questions.length) throw invalid();
  return answers.map((answer, index) => {
    const question = questions[index]!;
    const other = (answer.other ?? "").trim();
    const chosen = answer.selected ?? [];
    if (
      runes(other) > 1000 ||
      (!question.multiSelect && chosen.length > 1) ||
      chosen.length > question.options.length
    )
      throw invalid();
    const offered = new Set(question.options.map((option) => option.label));
    const selected: string[] = [];
    for (const label of chosen) {
      if (!offered.has(label) || selected.includes(label)) throw invalid();
      selected.push(label);
    }
    if (!selected.length && !other) throw invalid();
    return other ? { selected, other } : { selected };
  });
}

function withSet(state: ConversationState, set: StoredQuestionSet): ConversationState {
  return {
    ...state,
    questionSets: [set, ...state.questionSets.filter((item) => item.id !== set.id)].slice(
      0,
      keepSets,
    ),
  };
}

export function openQuestionSet(
  state: ConversationState,
  input: { id: string; runId: string; callId: string; questions: Question[]; now: number },
): { next?: ConversationState; result: { set: StoredQuestionSet; created: boolean } } {
  const repeated = state.questionSets.find(
    (set) => set.runId === input.runId && set.callId === input.callId,
  );
  if (repeated) return { result: { set: repeated, created: false } };
  const set: StoredQuestionSet = {
    id: input.id,
    runId: input.runId,
    callId: input.callId,
    conversationId: state.id,
    questions: normalizeQuestions(input.questions),
    state: "pending",
    handedOff: false,
    continued: false,
    createdAt: nowText(input.now),
    waitUntil: nowText(input.now + questionWaitMs),
    expiresAt: nowText(input.now + questionTtlMs),
  };
  const others = state.questionSets.map((item) =>
    item.runId === input.runId && item.state === "pending"
      ? { ...item, state: "superseded" as const }
      : item,
  );
  return { next: withSet({ ...state, questionSets: others }, set), result: { set, created: true } };
}

export function answerQuestionSet(
  state: ConversationState,
  id: string,
  answers: AgentQuestionAnswer[],
  now: number,
  windowOpenedAt: number,
): { next: ConversationState; result: StoredQuestionSet } {
  const current = state.questionSets.find((set) => set.id === id);
  if (!current) throw new RunStateError("not_found");
  if (current.state !== "pending" || Date.parse(current.expiresAt) <= now)
    throw new RunStateError("conflict");
  const nobodyWaiting =
    current.handedOff ||
    now >= Date.parse(current.waitUntil) ||
    Date.parse(current.createdAt) < windowOpenedAt;
  const answered: StoredQuestionSet = {
    ...current,
    state: "answered",
    answers: validateAnswers(current.questions, answers),
    answeredAt: nowText(now),
    handedOff: nobodyWaiting,
    continued: nobodyWaiting,
  };
  return { next: withSet(state, answered), result: answered };
}

export function questionContinuationPrompt(set: AgentQuestionSet): string {
  const lines = set.questions.flatMap((question, index) => {
    const answer = set.answers?.[index];
    if (!answer) return [];
    const parts = [...answer.selected, ...(answer.other ? [answer.other] : [])];
    return [`- ${question.header}: ${parts.join("; ")}`];
  });
  return `My answers to your questions:\n${lines.join("\n")}\n\nContinue the request above with these answers.`;
}
