import type { Item, ItemOf } from "@misty/agent-kit/turns/turnItemTypes";
import { questionWaiting } from "@misty/agent-kit/turns/turnView";
import type { SharedQuestionAnswer, SharedTurn } from "./sharedWorkspaces";

const MAX_PLAIN_QUESTIONS = 20;
const MAX_REQUEST_ID_LEN = 128;

// Mirror the server (Go) and sender host (Rust) strict fail-closed classifier.
// Permissions, approvals, destructive actions, plans, payments, and secrets always stay with the sender.
const RESTRICTED_QUESTION_ACTION =
  /\b(permission|permissions|approve|approved|approval|approvals|authorize|authorization|sudo|bypass|allow[\s_-]?tool|allow[\s_-]?once|allow[\s_-]?always|allow[\s_-]?thread|grant[\s_-]+(?:access|permission|folder)|elevate|root[\s_-]+access|delete|deletion|force[\s_-]+push|git[\s_-]+push|push|deploy|publish|plan|proposed[\s_-]?plan|approve[\s_-]?plan|keep[\s_-]?planning|review[\s_-]?plan|payment|payments|billing|purchase|credit[\s_-]?card|bank[\s_-]?account|transfer[\s_-]?funds)\b|rm\s+-rf/i;

const RESTRICTED_QUESTION_SECRET =
  /\b(secret|secrets|password|passwords|passphrase|passphrases|token|tokens|api[\s_-]?key|api[\s_-]?keys|apikey|apikeys|otp|2fa|mfa|totp|one[\s_-]?time[\s_-]?code|verification[\s_-]?code|ssh[\s_-]?key|ssh[\s_-]?keys|private[\s_-]?key|private[\s_-]?keys|signing[\s_-]?key|master[\s_-]?key|encryption[\s_-]?key|recovery[\s_-]?key|recovery[\s_-]?code|backup[\s_-]?code|credential|credentials|client[\s_-]?secret|session[\s_-]?cookie|cookie|cookies|jwt|pem|pkcs|bearer)\b|\.env\b/i;

function isRestrictedText(text: string | null | undefined): boolean {
  const trimmed = text?.trim();
  if (!trimmed) return false;
  return RESTRICTED_QUESTION_ACTION.test(trimmed) || RESTRICTED_QUESTION_SECRET.test(trimmed);
}

/**
 * Strict fail-closed client classifier matching the server and sender computer checks.
 * Only open, unanswered plain `input_request` items qualify for teammate answers.
 */
export function isPlainSharedQuestion(item: Item): item is ItemOf<"input_request"> {
  if (item.type !== "input_request") return false;
  const reqId = item.requestId?.trim() ?? "";
  if (!reqId || reqId.length > MAX_REQUEST_ID_LEN) return false;
  if (!questionWaiting(item)) return false;
  if (
    !Array.isArray(item.questions) ||
    item.questions.length === 0 ||
    item.questions.length > MAX_PLAIN_QUESTIONS
  ) {
    return false;
  }
  for (const question of item.questions) {
    if (!question || typeof question.question !== "string" || !question.question.trim())
      return false;
    if (
      isRestrictedText(question.question) ||
      isRestrictedText(question.id) ||
      isRestrictedText(question.header)
    ) {
      return false;
    }
    if (question.options !== undefined) {
      if (!Array.isArray(question.options)) return false;
      for (const option of question.options) {
        if (!option || typeof option.label !== "string" || !option.label.trim()) return false;
        if (
          isRestrictedText(option.label) ||
          isRestrictedText(option.description) ||
          isRestrictedText(option.preview)
        ) {
          return false;
        }
      }
    }
  }
  return true;
}

/** Finds a recorded question answer for `requestId` on a shared turn. */
export function questionAnswerOf(
  turn: SharedTurn | undefined,
  requestId: string,
): SharedQuestionAnswer | undefined {
  return turn?.question_answers?.find((entry) => entry.request_id === requestId);
}

/**
 * Applies server-recorded `question_answers` onto a turn's `input_request` items so every viewer
 * immediately sees the winning answer and responder even before the next host snapshot uploads.
 */
export function withSharedQuestionAnswers(
  items: readonly Item[],
  answers: readonly SharedQuestionAnswer[] | undefined,
): Item[] {
  if (!answers?.length) return [...items];
  const byReq = new Map(answers.map((entry) => [entry.request_id, entry]));
  return items.map((item) => {
    if (item.type !== "input_request") return item;
    const recorded = byReq.get(item.requestId);
    if (!recorded) return item;
    if (item.answers != null && !recorded.delivered_at) return item;
    return {
      ...item,
      ...(item.answers == null ? { answers: recorded.answer, status: "completed" as const } : {}),
      answeredByUserId: item.answeredByUserId || recorded.answered_by_user_id || null,
      answeredByName: item.answeredByName || recorded.answered_by_name || null,
    };
  });
}

/** Human-readable responder label for an answered question, e.g. `"You"` or `"Ben"`. */
export function questionResponderName(
  item: ItemOf<"input_request">,
  turn: SharedTurn | undefined,
  viewerId: string,
  nameOf: (userId: string) => string,
): string | undefined {
  const recorded = questionAnswerOf(turn, item.requestId);
  const useRecorded = item.answers == null || Boolean(recorded?.delivered_at);
  const responderId =
    (useRecorded ? recorded?.answered_by_user_id : undefined) || item.answeredByUserId || "";
  if (responderId && responderId === viewerId) return "You";
  if (responderId) {
    const known = nameOf(responderId);
    if (known && known !== "Someone") return known;
  }
  const fallback =
    (useRecorded ? recorded?.answered_by_name : undefined) || item.answeredByName || "";
  return fallback.trim() || undefined;
}

/** Extracts clear user-facing errors from server question-answer responses. */
export function sharedQuestionErrorText(error: unknown): string {
  const obj = error as {
    code?: string;
    message?: string;
    answered_by_name?: string;
    body?: { code?: string; message?: string; answered_by_name?: string };
  } | null;
  const code = obj?.code ?? obj?.body?.code ?? "";
  const bodyMessage = obj?.body?.message;
  const answeredBy = obj?.answered_by_name ?? obj?.body?.answered_by_name;
  switch (code) {
    case "already_answered":
      return (
        bodyMessage ||
        (answeredBy ? `Already answered by ${answeredBy}.` : "Already answered by someone else.")
      );
    case "sender_offline":
      return "The sender's computer is offline.";
    case "teammate_answers_disabled":
      return "Only the sender can answer questions in this workspace.";
    case "only_sender_can_answer":
      return "Only the sender can answer this request.";
    case "secret_in_answer":
      return "Answers cannot contain secrets or credentials.";
    case "turn_over":
      return "This turn is no longer running.";
    default:
      if (bodyMessage) return bodyMessage;
      if (error instanceof Error && error.message) return error.message;
      return String(error);
  }
}
