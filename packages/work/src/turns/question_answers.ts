import type { RequestAnswer } from "../host/host_types";
import type { Question } from "./turn_item_types";

/** What was picked for a question, and what was typed instead or as well. */
export interface QuestionChoice {
  picked: string[];
  own: string;
}

/** By question text, which is how the agents know a question. */
export type QuestionChoices = ReadonlyMap<string, QuestionChoice>;

export type EngineAnswers = Record<string, string | string[]>;

const none: QuestionChoice = { picked: [], own: "" };

export const choiceOf = (choices: QuestionChoices, question: Question) =>
  choices.get(question.question) ?? none;

/** Picks an option. A question with one answer keeps only the last one picked. */
export function withPicked(
  choices: QuestionChoices,
  question: Question,
  label: string,
): Map<string, QuestionChoice> {
  const { picked, own } = choiceOf(choices, question);
  const next = !question.multiple
    ? [label]
    : picked.includes(label)
      ? picked.filter((item) => item !== label)
      : [...picked, label];
  return new Map(choices).set(question.question, { picked: next, own });
}

/** Writes an answer of the person's own. It takes the place of the option picked for a question with one answer. */
export function withOwn(
  choices: QuestionChoices,
  question: Question,
  own: string,
): Map<string, QuestionChoice> {
  const picked = question.multiple ? choiceOf(choices, question).picked : [];
  return new Map(choices).set(question.question, { picked, own });
}

export function answerOf(
  question: Question,
  choice: QuestionChoice | undefined,
): string | string[] | null {
  const own = choice?.own.trim() ?? "";
  const picked = choice?.picked ?? [];
  if (question.multiple) {
    const all = own ? [...picked, own] : picked;
    return all.length ? all : null;
  }
  return picked[0] || own || null;
}

export const allAnswered = (questions: readonly Question[], choices: QuestionChoices) =>
  questions.every((question) => answerOf(question, choices.get(question.question)));

/** Every answer, as the agent expects them. */
export function engineAnswers(
  questions: readonly Question[],
  choices: QuestionChoices,
): EngineAnswers {
  const answers: EngineAnswers = Object.create(null);
  for (const question of questions) {
    const answer = answerOf(question, choices.get(question.question));
    if (answer) answers[question.question] = answer;
  }
  return answers;
}

/** What an agent is told when its questions are skipped. Claude takes no answers as one; the others need a refusal. */
export const skippedAnswer = (engine: string): RequestAnswer =>
  engine === "claude"
    ? { kind: "input", answer: {} }
    : { kind: "approval", answer: { decision: "deny" } };
