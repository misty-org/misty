import {
  lazy,
  Suspense,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { ChevronDown, ChevronUp, List, ListOrdered } from "lucide-react";
import {
  BackButton,
  Button,
  ChoiceList,
  IconButton,
  Input,
  QuestionFiles,
  QuestionPanel,
  Text,
} from "@misty-ui/desktop";
import { maxMistyDraftAttachments } from "@features/agents/conversations/composer/mistyImageValues";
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
import {
  pickQuestionFile,
  questionAnswerTooLarge,
  withQuestionFiles,
  type QuestionFile,
} from "./questionFiles";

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

// These documents belong to the private review, so keep them on this question only, never in a
// draft that can be sent to a shared thread.
function setAside(question: Question, choice: QuestionChoice | undefined) {
  return !question.multiple && Boolean(choice?.picked.length);
}

type QuestionProps = {
  runId: string;
  item: ItemOf<"input_request">;
  conversationId?: string;
  checkRun?: (runId: string) => void;
  privateFiles?: boolean;
};

export function EngineQuestionCard(props: QuestionProps) {
  const { runId, item, privateFiles, checkRun } = props;
  // Recycled cards must never carry an answer or a pending picker into a new request.
  const key = JSON.stringify([
    runId,
    item.threadId,
    item.turnId,
    item.id,
    item.requestId,
    item.questions,
    Boolean(privateFiles && checkRun && questionWaiting(item)),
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
  checkRun,
  privateFiles,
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
  const [files, setFiles] = useState(new Map<string, QuestionFile[]>());
  const [preparing, setPreparing] = useState<string>();
  const pending = useRef<symbol | null>(null);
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
  const busy = sending || preparing !== undefined;
  const progress = useQuestionProgress(
    item.questions,
    (q) => Boolean(answerOf(q, choices.get(q.question)) || files.get(q.id)?.length),
    closed || busy,
    // What was asked and answered shows whole.
    { page: closed ? null : draft.page, hidden: draft.hidden },
    (next) => change(() => next),
  );
  const full = Array.from(files.values()).flat().length >= maxMistyDraftAttachments;
  const canAttach = privateFiles && checkRun && !closed && distinct;
  useLayoutEffect(
    () => () => {
      pending.current = null;
    },
    [],
  );

  const attach = async (question: Question, pasted?: File) => {
    if (!canAttach || !checkRun || pending.current || busy || full) return;
    progress.cancel();
    const slot = Symbol();
    pending.current = slot;
    setPreparing(question.id);
    setError("");
    try {
      const file = await pickQuestionFile(() => {
        if (pending.current !== slot) throw new Error("This request has closed.");
        checkRun(runId);
      }, pasted);
      if (!file || pending.current !== slot) return;
      const current = files.get(question.id) ?? [];
      if (current.some(({ name }) => name === file.name))
        throw new Error("Remove the existing document before attaching one with the same name.");
      setFiles(new Map(files).set(question.id, [...current, file]));
      if (!question.multiple) write(question, choices.get(question.question)?.own ?? "");
    } catch (reason) {
      if (pending.current === slot)
        setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      if (pending.current === slot) {
        pending.current = null;
        setPreparing(undefined);
      }
    }
  };

  const pick = (question: Question, label: string) => {
    change((current) => ({ choices: withPicked(current.choices, question, label) }));
    progress.afterSelection(question);
  };
  const write = (question: Question, own: string) => {
    progress.cancel();
    change((current) => ({ choices: withOwn(current.choices, question, own) }));
  };

  const send = async (skip: boolean) => {
    if (closed || busy || pending.current || (!skip && (!progress.complete || progress.guided)))
      return;
    progress.cancel();
    setSending(true);
    setError("");
    try {
      const answers: EngineAnswers = Object.create(null);
      if (!skip) {
        for (const question of item.questions) {
          const choice = choices.get(question.question);
          const answer = withQuestionFiles(
            answerOf(question, choice),
            setAside(question, choice) ? undefined : files.get(question.id),
          );
          if (answer) answers[question.question] = answer;
        }
        if (files.size && questionAnswerTooLarge(answers))
          throw new Error(
            "Answers with documents must fit in 64 KiB. Shorten the answer or remove a file.",
          );
      }
      checkRun?.(runId);
      await answerQuestion(runId, item.requestId, skip ? null : answers);
      setFiles(new Map());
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
    if (closed || busy || collapsed || event.defaultPrevented || event.nativeEvent.isComposing)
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
    const documents = files.get(question.id) ?? [];
    const restorable = displaced && Boolean(choice?.own || documents.length);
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
            disabled={closed || busy}
          />
        ) : null}
        {question.options.length && !question.freeText ? null : (
          <Input
            aria-label={`Your own answer: ${question.question}`}
            placeholder={question.options.length ? "Something else" : "Your answer"}
            value={displaced ? "" : (choice?.own ?? "")}
            disabled={closed || busy}
            onFocus={() => {
              progress.cancel();
              progress.setEditing(true);
            }}
            onBlur={() => progress.setEditing(false)}
            onPaste={
              canAttach && !restorable
                ? (event) => {
                    const files = event.clipboardData.files;
                    if (!files?.length || event.clipboardData.getData("text/plain")) return;
                    event.preventDefault();
                    event.stopPropagation();
                    if (files.length > 1 || full)
                      setError(
                        full
                          ? "Remove a document before adding another."
                          : "Paste one document at a time.",
                      );
                    else void attach(question, files[0]);
                  }
                : undefined
            }
            onChange={(event) => write(question, event.target.value)}
            onKeyDown={(event) =>
              selectOption(event, question, answerBoxShortcutDigit(event.nativeEvent))
            }
          />
        )}
        {!closed && restorable && (
          <Button
            variant="quiet"
            className="justify-self-start"
            disabled={busy}
            onClick={() => write(question, choice?.own ?? "")}
          >
            {documents.length ? "Restore answer with documents" : "Restore typed answer"}
          </Button>
        )}
        {canAttach && !restorable && (!question.options.length || question.freeText) && (
          <QuestionFiles
            question={question.question}
            files={documents}
            preparing={preparing === question.id}
            disabled={busy}
            full={full}
            onAttach={() => void attach(question)}
            onRemove={(index) => {
              progress.cancel();
              const next = new Map(files);
              const kept = (files.get(question.id) ?? []).filter((_, i) => i !== index);
              if (kept.length) next.set(question.id, kept);
              else next.delete(question.id);
              setFiles(next);
              setError("");
            }}
          />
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
              disabled={busy}
              onClick={progress.toggleGuide}
            >
              {guided ? <List /> : <ListOrdered />}
            </IconButton>
          )}
          <IconButton
            label={collapsed ? "Show question" : "Hide question"}
            aria-expanded={!collapsed}
            disabled={busy}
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
                  <BackButton label="Previous question" disabled={busy} onClick={progress.back} />
                )}
                <Button
                  variant="primary"
                  disabled={!progress.canAdvance || busy}
                  onClick={progress.next}
                >
                  {progress.isLast ? "Review answers" : "Next"}
                </Button>
              </>
            ) : (
              <Button
                variant="primary"
                disabled={!progress.complete || busy}
                onClick={() => void send(false)}
              >
                Answer
              </Button>
            )}
            {canSkip ? (
              <Button variant="quiet" disabled={busy} onClick={() => void send(true)}>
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
