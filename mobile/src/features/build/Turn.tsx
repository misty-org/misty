import { usageLimitNotices } from "@misty/agent-kit/progress/usageLimits";
import { healMarkdown } from "@misty/core/markdown/healMarkdown";
import { tookText } from "@misty/agent-kit/progress/stepView";
import { turnPhrase } from "@misty/agent-kit/progress/turnModel";
import {
  cardLine,
  endedWords,
  helperName,
  helperSteps,
  helperWords,
  type CardItem,
} from "@misty/agent-kit/turns/turnBody";
import { showsTodos, todoTasks } from "@misty/agent-kit/turns/todoTasks";
import type { TurnHelper } from "@misty/agent-kit/turns/turnItems";
import type { ApprovalDecision, Item, ItemOf } from "@misty/agent-kit/turns/turnItemTypes";
import { questionWaiting } from "@misty/agent-kit/turns/turnView";
import {
  Button,
  ButtonPair,
  FileKindMark,
  Markdown,
  Notice,
  Text,
  ToolList,
  ToolRow,
  TurnChanges,
  TurnStatus,
  TurnTasks,
  type ToolRowState,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { memo } from "react";
import { View } from "react-native";
import { WebView } from "react-native-webview";
import { LinkCards } from "@/features/spaces/chats/LinkCards";
import { kindOf } from "@/features/library/kinds";
import { readTurn } from "@/state/turnReading";
import type { ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import type { WentOn } from "@misty/agent-kit/conversation/wentOn";
import { HelperBody } from "./HelperBody";
import { MessageActions, ReplyFoot } from "./MessageActions";
import { PlanReview, type PlanAnswers } from "./PlanReview";
import { Steps, ThinkingRow } from "./Steps";

const copy = (code: string) => void Clipboard.setStringAsync(code);

type AskedProps = {
  text: string;
  quote?: string;
  files?: readonly { name: string }[];
  onQuote?: (text: string) => void;
  onAgain?: () => void;
};

/** What the person asked, on their side of the page. */
export function Asked({ onQuote, onAgain, ...said }: AskedProps) {
  return (
    <View className="ml-12 self-end">
      <MessageActions text={said.text} onQuote={onQuote} onAgain={onAgain}>
        <Bubble {...said} />
      </MessageActions>
    </View>
  );
}

function Bubble({ text, quote, files }: AskedProps) {
  return (
    <View className="gap-1.5 rounded-xl bg-charcoal-hover px-3 py-2">
      {quote ? (
        <View className="border-l-2 border-charcoal-border-strong pl-2">
          <Text size="meta" tone="muted" numberOfLines={3}>
            {quote}
          </Text>
        </View>
      ) : null}
      {files?.map((file, index) => (
        <View key={index} className="flex-row items-center gap-1.5">
          <FileKindMark bare kind={kindOf(file.name)} />
          <Text oneLine size="meta" className="min-w-0 shrink">
            {file.name}
          </Text>
        </View>
      ))}
      <Text size="body" tone="bright">
        {text}
      </Text>
    </View>
  );
}

type TurnProps = {
  turn: ConversationTurn;
  /** Why the agent can't go on now, such as a computer that is asleep. */
  paused?: string;
  /** Shows what a turn did to a file. */
  onFile?: (runId: string, path: string) => void;
  /** Asks for the same again. Left out while something runs or for a turn that isn't the last. */
  onRetry?: (prompt: string) => void;
  /** Switches to another model on the conversation's computer and retries the failed prompt. */
  onSwitchModel?: (prompt: string) => void;
  /** Starts a message about something that was said. */
  onQuote?: (text: string) => void;
  /** Forks the conversation from this finished reply. */
  onFork?: () => void;
  /** Opens everything that is changed in the workspace. */
  onReview?: () => void;
  plan?: PlanAnswers;
  /** Where its plan can be saved. */
  workspaceId?: string;
  /** Viewer user ID and name lookup for shared-workspace question responder labels. */
  viewerId?: string;
  nameOf?: (userId: string) => string;
};

/** One request and everything the agent did for it, in the order it happened. */
export const Turn = memo(function Turn({
  turn,
  paused,
  onFile,
  onRetry,
  onSwitchModel,
  onQuote,
  onFork,
  onReview,
  plan,
  workspaceId,
  viewerId,
  nameOf,
}: TurnProps) {
  const reading = readTurn(turn);
  const { said, wentOn, files, prompt, view, body, live, status, answer, failure, remaining } =
    reading;
  const steps = body.segments.filter((segment) => segment.kind === "steps");
  const now = turnPhrase({
    progress: body.progress,
    engine: view,
    writing: body.segments.at(-1)?.kind === "text",
  });
  const retry =
    onRetry && prompt ? (
      <Button label="Try again" onPress={() => onRetry(prompt)} className="self-start" />
    ) : null;
  return (
    <View className="gap-4">
      {said?.body ? (
        <Asked
          text={said.body}
          quote={said.quote}
          files={files}
          onQuote={onQuote}
          onAgain={onRetry && prompt ? () => onRetry(prompt) : undefined}
        />
      ) : null}
      {wentOn ? <WentOnRow {...wentOn} /> : null}
      {body.segments.map((segment, index) => {
        const thinking = segment.thinking && {
          text: segment.thinking.text,
          answering: !live || segment.thinking.over,
        };
        if (segment.kind === "card") return <Card key={segment.key} item={segment.card!} />;
        if (segment.kind === "thought")
          return thinking ? (
            <ToolList key={segment.key} plain>
              <ThinkingRow {...thinking} />
            </ToolList>
          ) : null;
        if (segment.kind === "said")
          return <Asked key={segment.key} text={segment.text ?? ""} onQuote={onQuote} />;
        if (segment.kind === "steps")
          return (
            <View key={segment.key} className="gap-2">
              <Steps
                items={segment.steps ?? []}
                live={live && segment === steps.at(-1)}
                thinking={thinking}
              />
            </View>
          );
        const text = segment.text ?? "";
        return (
          <Markdown
            key={segment.key}
            text={live && index === body.segments.length - 1 ? healMarkdown(text) : text}
            onCopy={copy}
          />
        );
      })}
      {usageLimitNotices(body.progress).map((text) => (
        <Text key={text}>{text}</Text>
      ))}
      <Helpers helpers={view?.helpers ?? []} />
      {body.items.map((item) => (
        <Decided key={item.id} item={item} viewerId={viewerId} nameOf={nameOf} />
      ))}
      {view?.plan ? (
        <PlanReview item={view.plan} ended={!live} answers={plan} workspaceId={workspaceId} />
      ) : null}
      {showsTodos(body.todos.todos, live) ? (
        <TurnTasks head={body.todos.note} tasks={todoTasks(body.todos.todos, live)} />
      ) : null}
      {live ? (
        <TurnStatus
          phrase={paused ?? now.phrase}
          kind={paused ? undefined : now.kind}
          waiting={now.waiting || Boolean(paused)}
          since={paused ? undefined : now.since}
          tookText={tookText}
        />
      ) : null}
      {!live && answer ? <LinkCards text={answer} /> : null}
      {!live && answer ? (
        <ReplyFoot
          reading={reading}
          onQuote={onQuote}
          onFork={status === "completed" ? onFork : undefined}
        />
      ) : null}
      {live ? null : (
        <TurnChanges
          files={
            onFile
              ? body.changes.map((file) => ({
                  ...file,
                  onOpen: () => onFile(turn.run.id, file.path),
                }))
              : body.changes
          }
          action={
            onReview ? (
              <Button size="sm" variant="quiet" label="Review changes" onPress={onReview} />
            ) : undefined
          }
        />
      )}
      {remaining.length ? (
        <View className="gap-1.5">
          <Text tone="failed" weight="medium">
            Not finished
          </Text>
          {remaining.map((item) => (
            <View key={item.requirement}>
              <Text>{item.requirement}</Text>
              {item.reason ? (
                <Text size="meta" tone="muted">
                  {item.reason}
                </Text>
              ) : null}
            </View>
          ))}
          {retry}
        </View>
      ) : status === "canceled" ? (
        <View className="gap-2">
          <View>
            <Text tone="muted" weight="medium">
              {endedWords.stopped}
            </Text>
            <Text size="meta" tone="muted">
              {endedWords.kept}
            </Text>
          </View>
          {retry}
        </View>
      ) : status === "failed" ? (
        onRetry && prompt && onSwitchModel ? (
          <View className="gap-2">
            <Notice tone="error" message={failure || endedWords.failed} />
            {/rate\s*limit|usage\s*limit|quota|\b429\b|billing/i.test(failure) ? (
              <ButtonPair>
                <Button variant="secondary" label="Try again" onPress={() => onRetry(prompt)} />
                <Button
                  variant="primary"
                  label="Switch to…"
                  onPress={() => onSwitchModel(prompt)}
                />
              </ButtonPair>
            ) : (
              <ButtonPair>
                <Button
                  variant="secondary"
                  label="Switch to…"
                  onPress={() => onSwitchModel(prompt)}
                />
                <Button variant="primary" label="Try again" onPress={() => onRetry(prompt)} />
              </ButtonPair>
            )}
          </View>
        ) : (
          <Notice
            tone="error"
            message={failure || endedWords.failed}
            action={
              onRetry && prompt ? { label: "Try again", onPress: () => onRetry(prompt) } : undefined
            }
          />
        )
      ) : null}
    </View>
  );
});

/** The start of a turn that nobody typed: why the chat went on, and what was reported to it. */
function WentOnRow({ why, reports }: WentOn) {
  const told = reports.filter(({ title, text }) => text || title !== why);
  return (
    <ToolList plain>
      <ToolRow name={why}>
        {told.length
          ? told.map(({ id, title, text }) => (
              <View key={id}>
                {title === why ? null : <Text weight="medium">{title}</Text>}
                {text ? (
                  <Text selectable tone="muted">
                    {text}
                  </Text>
                ) : null}
              </View>
            ))
          : null}
      </ToolRow>
    </ToolList>
  );
}

const helperStates: Record<TurnHelper["state"], ToolRowState> = {
  working: "running",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
};

function Helpers({ helpers }: { helpers: TurnHelper[] }) {
  if (!helpers.length) return null;
  return (
    <ToolList>
      {helpers.map((helper) => (
        <ToolRow
          key={helper.id}
          kind="agent"
          name={helperWords[helper.state]}
          target={helperName(helper)}
          end={helperSteps(helper)}
          state={helperStates[helper.state]}
        >
          <HelperBody helper={helper} />
        </ToolRow>
      ))}
    </ToolList>
  );
}

const decided: Record<ApprovalDecision["decision"], string> = {
  allow_once: "You allowed this once",
  allow_thread: "You allowed this for the thread",
  allow_always: "You always allow this",
  deny: "You denied this",
  deny_with_note: "You denied this",
  cancel: "You canceled this",
};

/** What the person answered earlier, kept where it was asked. */
function Decided({
  item,
  viewerId,
  nameOf,
}: {
  item: Item;
  viewerId?: string;
  nameOf?: (userId: string) => string;
}) {
  if (item.type === "approval_request" && item.answer)
    return (
      <View>
        <Text tone="muted">{decided[item.answer.decision]}</Text>
        <Text mono={item.kind === "command"} size="caption" numberOfLines={2}>
          {item.prompt}
        </Text>
      </View>
    );
  if (item.type === "input_request" && !questionWaiting(item))
    return <Answered item={item} viewerId={viewerId} nameOf={nameOf} />;
  return null;
}

function Answered({
  item,
  viewerId,
  nameOf,
}: {
  item: ItemOf<"input_request">;
  viewerId?: string;
  nameOf?: (userId: string) => string;
}) {
  const answers = (item.answers ?? {}) as Record<string, string | string[] | undefined>;
  const given = item.questions.filter(
    (question) => answers[question.question] ?? answers[question.id],
  );
  if (!given.length)
    return (
      <Text tone="muted">
        {item.status === "interrupted" ? "Not answered" : "You skipped the questions"}
      </Text>
    );
  const responderId = item.answeredByUserId?.trim() || "";
  const responder = responderId
    ? responderId === viewerId
      ? "You"
      : nameOf?.(responderId) && nameOf(responderId) !== "Someone"
        ? nameOf(responderId)
        : item.answeredByName?.trim() || undefined
    : item.answeredByName?.trim() || undefined;
  return (
    <View className="gap-2">
      {responder ? <Text size="caption" tone="muted">{`Answered by ${responder}`}</Text> : null}
      {given.map((question) => {
        const value = answers[question.question] ?? answers[question.id];
        return (
          <View key={question.id}>
            <Text tone="muted">{question.question}</Text>
            <Text selectable>{[value].flat().filter(Boolean).join(", ")}</Text>
          </View>
        );
      })}
    </View>
  );
}

function Card({ item }: { item: CardItem }) {
  switch (item.type) {
    case "notice":
      return <Notice tone={item.level === "error" ? "error" : "default"} message={item.message} />;
    case "html_render":
      return <Drawn item={item} />;
    default:
      return (
        <Text size="meta" tone="muted">
          {cardLine(item)}
        </Text>
      );
  }
}

/** A page the agent drew. It keeps nothing, and a link in it goes nowhere. */
function Drawn({ item }: { item: ItemOf<"html_render"> }) {
  return (
    <View className="overflow-hidden rounded-lg border-[0.5px] border-charcoal-border-strong">
      {item.title ? (
        <View className="border-b-[0.5px] border-charcoal-border-strong px-3 py-1.5">
          <Text size="meta" tone="muted">
            {item.title}
          </Text>
        </View>
      ) : null}
      <WebView
        source={{ html: item.html }}
        originWhitelist={["about:*"]}
        onShouldStartLoadWithRequest={({ url }) => url === "about:blank"}
        setSupportMultipleWindows={false}
        incognito
        allowsLinkPreview={false}
        nestedScrollEnabled
        style={{ height: item.height ?? 280, backgroundColor: "transparent" }}
      />
    </View>
  );
}
