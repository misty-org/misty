import { lazy, Suspense, useEffect, useState, type KeyboardEvent } from "react";
import { ChevronDown, ChevronUp, List, ListOrdered } from "lucide-react";
import {
  BackButton,
  Button,
  ChoiceList,
  IconButton,
  Input,
  QuestionPanel,
  Text,
} from "@misty-ui/desktop";
import type { ItemOf, Question } from "@misty/agent-kit/turns/turnItemTypes";
import { questionWaiting } from "@misty/agent-kit/turns/turnView";
import { desktopOs } from "@shared/platform/desktopOs";
import {
  answerOf,
  withOwn,
  withPicked,
  type EngineAnswers,
  type QuestionChoice,
} from "@misty/agent-kit/turns/questionAnswers";
import { useTurnAnswers } from "@features/agents/turns/turnAnswers";
import { answerEngineQuestion } from "./engineApi";
import { forgetQuestionDraft, useQuestionDraft } from "./questionDrafts";
import { useQuestionProgress } from "./useQuestionProgress";

const QuestionPreview = lazy(() => import("./QuestionPreview"));

// Leave Alt+numpad and macOS keyboard layouts that type ASCII with Option alone.
function answerBoxShortcutDigit(event: globalThis.KeyboardEvent): number {
  if (event.metaKey || event.shiftKey) return Number.NaN;
  const isMac = desktopOs() === "macos";
  const optionDigit = event.altKey && !event.ctrlKey;
  const controlDigit = event.ctrlKey && !event.altKey && isMac;
  if (!optionDigit && !controlDigit) return Number.NaN;
  if (optionDigit && isMac && /^[!-/:-~]$/.test(event.key)) return Number.NaN;
  const match = /^Digit([1-9])$/.exec(event.code);
  return match ? Number(match[1]) : Number.NaN;
}

/** The person picked one of the choices, so what they typed waits behind it. */
function setAside(question: Question, choice: QuestionChoice | undefined) {
  return !question.multiple && Boolean(choice?.picked.length);
}

type QuestionProps = {
  runId: string;
  item: ItemOf<"input_request">;
  conversationId?: string;
};

export function EngineQuestionCard(props: QuestionProps) {
  const { runId, item } = props;
  // Recycled cards must never carry an answer or a pending picker into a new request.
  const key = JSON.stringify([
    runId,
    item.threadId,
    item.turnId,
    item.id,
    item.requestId,
    item.questions,
  ]);
  return (
    <div data-question-request={key}>
      <QuestionRequest key={key} requestKey={key} {...props} />
    </div>
  );
}

function QuestionRequest({
  requestKey,
  runId,
  item,
  conversationId,
}: QuestionProps & { requestKey: string }) {
  const {
    answerQuestion = answerEngineQuestion,
    mayAnswer,
    mayAnswerQuestion,
    maySkipQuestion,
    questionHint,
    questionAnsweredBy,
  } = useTurnAnswers();
  // Claude keys answers by question text. Codex also maps the text back to a native ID.
  const distinct =
    new Set(item.questions.map((q) => q.id)).size === item.questions.length &&
    new Set(item.questions.map((q) => q.question)).size === item.questions.length;
  const { draft, change } = useQuestionDraft(
    requestKey,
    { runId, itemId: item.id, conversationId, count: item.questions.length },
    distinct && item.questions.length > 1,
  );
  const { choices } = draft;
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState<"answered" | "skipped">();
  const [error, setError] = useState("");
  const waiting = questionWaiting(item);
  useEffect(() => {
    if (!waiting) forgetQuestionDraft(requestKey);
  }, [requestKey, waiting]);
  const canAnswer = mayAnswerQuestion ? mayAnswerQuestion(runId, item) : mayAnswer(runId);
  const canSkip = maySkipQuestion ? maySkipQuestion(runId, item) : true;
  const closed = !waiting || Boolean(sent) || !canAnswer;
  const answeredBy =
    questionAnsweredBy?.(runId, item) ?? (item.answeredByName?.trim() || undefined);
  const hint = waiting ? questionHint?.(runId, item) : undefined;
  const recordedAnswers =
    item.answers && typeof item.answers === "object"
      ? (item.answers as Record<string, string | string[] | undefined>)
      : undefined;
  const progress = useQuestionProgress(
    item.questions,
    (q) => Boolean(answerOf(q, choices.get(q.question))),
    closed || sending,
    // What was asked and answered shows whole.
    { page: closed ? null : draft.page, hidden: draft.hidden },
    (next) => change(() => next),
  );
  const pick = (question: Question, label: string) => {
    change((current) => ({ choices: withPicked(current.choices, question, label) }));
    progress.afterSelection(question);
  };
  const write = (question: Question, own: string) => {
    progress.cancel();
    change((current) => ({ choices: withOwn(current.choices, question, own) }));
  };

  const send = async (skip: boolean) => {
    if (closed || sending || (!skip && (!progress.complete || progress.guided))) return;
    progress.cancel();
    setSending(true);
    setError("");
    try {
      const answers: EngineAnswers = Object.create(null);
      if (!skip) {
        for (const question of item.questions) {
          const answer = answerOf(question, choices.get(question.question));
          if (answer) answers[question.question] = answer;
        }
      }
      await answerQuestion(runId, item.requestId, skip ? null : answers);
      setSent(skip ? "skipped" : "answered");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setSending(false);
    }
  };

  const { active: first, guided, collapsed } = progress;
  const single = guided || item.questions.length === 1 ? first : undefined;
  const selectOption = (event: KeyboardEvent, question: Question, digit: number) => {
    if (closed || sending || collapsed || event.defaultPrevented || event.nativeEvent.isComposing)
      return;
    const option = question.options[digit - 1];
    if (!option || digit > 9) return;
    event.preventDefault();
    event.stopPropagation();
    if (!event.repeat) pick(question, option.label);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!single || (event.target as HTMLElement).closest("input")) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    selectOption(event, single, Number(event.key));
  };
  const answers = (question: Question) => {
    const choice = choices.get(question.question);
    const displaced = setAside(question, choice);
    return (
      <>
        {question.options.length ? (
          <ChoiceList
            label={question.question}
            multiple={question.multiple}
            options={question.options.map((option) => ({
              label: option.label,
              description:
                option.description !== option.label ? (option.description ?? undefined) : undefined,
              preview: option.preview?.trim() ? (
                <Suspense
                  fallback={
                    <Text size="meta" wrap>
                      {option.preview}
                    </Text>
                  }
                >
                  <QuestionPreview text={option.preview} />
                </Suspense>
              ) : undefined,
            }))}
            selected={choice?.picked ?? []}
            onSelect={(label) => pick(question, label)}
            shortcuts={question === single}
            shortcutPrefix={progress.editing ? (desktopOs() === "macos" ? "⌥" : "Alt+") : undefined}
            disabled={closed || sending}
          />
        ) : null}
        {question.options.length && !question.freeText ? null : (
          <Input
            aria-label={`Your own answer: ${question.question}`}
            placeholder={question.options.length ? "Something else" : "Your answer"}
            value={displaced ? "" : (choice?.own ?? "")}
            disabled={closed || sending}
            onFocus={() => {
              progress.cancel();
              progress.setEditing(true);
            }}
            onBlur={() => progress.setEditing(false)}
            onChange={(event) => write(question, event.target.value)}
            onKeyDown={(event) =>
              selectOption(event, question, answerBoxShortcutDigit(event.nativeEvent))
            }
          />
        )}
        {!closed && displaced && choice?.own && (
          <Button
            variant="quiet"
            className="justify-self-start"
            disabled={sending}
            onClick={() => write(question, choice.own)}
          >
            Restore typed answer
          </Button>
        )}
      </>
    );
  };
  if (!first) return null;
  return (
    <QuestionPanel
      label="Question"
      title={
        <>
          {guided && first.header ? (
            <Text size="meta" tone="muted">
              {first.header}
            </Text>
          ) : null}
          <Text wrap size="control" tone="bright" weight="medium">
            {first.question}
          </Text>
        </>
      }
      aside={
        guided ? `${progress.index + 1} of ${item.questions.length}` : first.header || undefined
      }
      end={
        <>
          {!collapsed && distinct && item.questions.length > 1 && (
            <IconButton
              label={guided ? "Show all questions" : "One question at a time"}
              disabled={sending}
              onClick={progress.toggleGuide}
            >
              {guided ? <List /> : <ListOrdered />}
            </IconButton>
          )}
          <IconButton
            label={collapsed ? "Show question" : "Hide question"}
            aria-expanded={!collapsed}
            disabled={sending}
            onClick={progress.toggleCollapse}
          >
            {collapsed ? <ChevronDown /> : <ChevronUp />}
          </IconButton>
        </>
      }
      error={collapsed ? undefined : error}
      onKeyDown={onKeyDown}
      actions={
        collapsed ? null : closed ? (
          <Text size="meta" tone="muted">
            {sent === "skipped"
              ? "Skipped"
              : sent === "answered"
                ? answeredBy
                  ? `Answered by ${answeredBy}`
                  : "Answered"
                : !waiting && recordedAnswers
                  ? answeredBy
                    ? `Answered by ${answeredBy}`
                    : "Answered"
                  : waiting
                    ? (hint ?? "Waiting for an answer")
                    : "No longer waiting"}
          </Text>
        ) : (
          <>
            {hint ? (
              <Text size="meta" tone="muted" className="mr-auto">
                {hint}
              </Text>
            ) : null}
            {guided ? (
              <>
                {progress.index > 0 && (
                  <BackButton
                    label="Previous question"
                    disabled={sending}
                    onClick={progress.back}
                  />
                )}
                <Button
                  variant="primary"
                  disabled={!progress.canAdvance || sending}
                  onClick={progress.next}
                >
                  {progress.isLast ? "Review answers" : "Next"}
                </Button>
              </>
            ) : (
              <Button
                variant="primary"
                disabled={!progress.complete || sending}
                onClick={() => void send(false)}
              >
                Answer
              </Button>
            )}
            {canSkip ? (
              <Button variant="quiet" disabled={sending} onClick={() => void send(true)}>
                Skip
              </Button>
            ) : null}
          </>
        )
      }
    >
      {!collapsed && (
        <div
          key={guided ? progress.index : "all"}
          ref={progress.optionsRef}
          className="grid min-w-0 gap-3"
        >
          {!waiting && recordedAnswers ? (
            item.questions.map((question) => {
              const value = recordedAnswers[question.question] ?? recordedAnswers[question.id];
              const shown = Array.isArray(value) ? value.join(", ") : value;
              if (!shown) return null;
              return (
                <div key={question.id || question.question} className="grid min-w-0 gap-1">
                  {item.questions.length > 1 ? (
                    <Text wrap size="meta" tone="muted">
                      {question.question}
                    </Text>
                  ) : null}
                  <Text wrap size="control" tone="bright">
                    {shown}
                  </Text>
                </div>
              );
            })
          ) : (
            <>
              {answers(first)}
              {!guided &&
                item.questions.slice(1).map((question) => (
                  <div key={question.id || question.question} className="grid min-w-0 gap-2 pt-2">
                    <Text wrap size="control" tone="bright" weight="medium">
                      {question.question}
                    </Text>
                    {answers(question)}
                  </div>
                ))}
            </>
          )}
        </div>
      )}
    </QuestionPanel>
  );
}
