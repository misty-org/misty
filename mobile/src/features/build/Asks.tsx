import type { RequestAnswer } from "@misty/agent-kit/host/hostTypes";
import {
  allAnswered,
  answerOf,
  choiceOf,
  engineAnswers,
  skippedAnswer,
  withOwn,
  withPicked,
  type QuestionChoice,
} from "@misty/agent-kit/turns/questionAnswers";
import type { ApprovalDecision, ItemOf } from "@misty/agent-kit/turns/turnItemTypes";
import { requestWords } from "@misty/agent-kit/turns/turnBody";
import {
  ActionSheet,
  approvalChoices,
  Button,
  ChoiceList,
  IconButton,
  Notice,
  QuestionPanel,
  TextField,
  Text,
} from "@misty-ui/mobile";
import * as Haptics from "expo-haptics";
import { Ellipsis } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";

type AskProps = {
  /** Sends the answer to the computer that asked. It throws when that one can't be reached. */
  onAnswer: (answer: RequestAnswer) => Promise<void>;
  /** Why it can't be answered now, such as a computer that is asleep. */
  unreachable?: string;
};

/** Sends one answer at a time and keeps why the last one didn't go through. */
function useAnswer(onAnswer: AskProps["onAnswer"]) {
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string>();
  const send = async (answer: RequestAnswer, feel: Haptics.NotificationFeedbackType) => {
    if (sending) return;
    setSending(true);
    setError(undefined);
    try {
      await onAnswer(answer);
      void Haptics.notificationAsync(feel);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      void Haptics.notificationAsync(Haptics.NotificationFeedbackType.Error);
    } finally {
      setSending(false);
    }
  };
  return { sending, error, send };
}

/** In a sheet with a Cancel of its own, these need more words. */
const sheetWords: Record<string, string> = {
  allow_always: "Always allow",
  cancel: "Cancel and stop the agent",
};

/** Takes the composer's place until it is answered, so a request can't scroll out of sight. */
export function ApprovalAsk({
  item,
  onAnswer,
  unreachable,
}: AskProps & { item: ItemOf<"approval_request"> }) {
  const [more, setMore] = useState(false);
  const [note, setNote] = useState("");
  const { sending, error, send } = useAnswer(onAnswer);
  const { actions, extra, warnings } = approvalChoices(item.options);
  const choose = (decision: (typeof actions)[number]["decision"]) => {
    const said = note.trim();
    const answer: ApprovalDecision =
      decision === "deny" && said ? { decision: "deny_with_note", note: said } : { decision };
    const { Success, Warning } = Haptics.NotificationFeedbackType;
    void send(
      { kind: "approval", answer },
      decision === "deny" || decision === "cancel" ? Warning : Success,
    );
  };
  const off = sending || Boolean(unreachable);
  const deny = actions.find((choice) => choice.decision === "deny");
  const allow = actions.find((choice) => choice.decision === "allow_once");
  const others = [...actions, ...extra].filter((choice) => choice !== deny && choice !== allow);
  const code = item.kind === "command";
  return (
    <>
      <QuestionPanel
        title={requestWords[item.kind]}
        line={item.reason ?? undefined}
        error={error ?? unreachable}
        actions={
          <>
            {others.length ? (
              <IconButton
                label="More answers"
                icon={Ellipsis}
                variant="secondary"
                disabled={off}
                className="mr-auto min-h-10 min-w-10"
                onPress={() => setMore(true)}
              />
            ) : null}
            {deny ? (
              <Button
                size="lg"
                variant="quiet"
                label={deny.label}
                disabled={off}
                onPress={() => choose("deny")}
              />
            ) : null}
            {allow ? (
              <Button
                size="lg"
                variant="primary"
                label={allow.label}
                busy={sending}
                disabled={off}
                onPress={() => choose("allow_once")}
              />
            ) : null}
          </>
        }
      >
        <ScrollView
          bounces={false}
          style={{ maxHeight: 160 }}
          className="rounded-lg bg-control-hover"
        >
          <Text selectable mono={code} size="meta" className="p-3">
            {item.prompt}
          </Text>
        </ScrollView>
        {[...warnings].map(([warning, labels]) => (
          <Notice key={warning} message={`${labels.join(", ")}: ${warning}`} />
        ))}
        {deny && !unreachable ? (
          <TextField
            label="Say why, then deny"
            value={note}
            editable={!sending}
            onChangeText={setNote}
          />
        ) : null}
      </QuestionPanel>
      <ActionSheet
        open={more}
        onClose={() => setMore(false)}
        label="More answers"
        rows={others.map(({ decision, label }) => ({
          label: sheetWords[decision] ?? label,
          danger: decision === "cancel",
          onPress: () => choose(decision),
        }))}
      />
    </>
  );
}

/** What the agent asks, one question at a time, with an answer of the person's own where it takes one. */
export function QuestionAsk({
  item,
  onAnswer,
  unreachable,
  engine,
  allowSkip = true,
  hint,
}: AskProps & {
  item: ItemOf<"input_request">;
  engine: string;
  allowSkip?: boolean;
  hint?: string;
}) {
  const { questions } = item;
  const [choices, setChoices] = useState<ReadonlyMap<string, QuestionChoice>>(new Map());
  const [at, setAt] = useState(0);
  const { sending, error, send } = useAnswer(onAnswer);
  const question = questions[at];
  if (!question) return null;
  const off = sending || Boolean(unreachable);
  const last = at === questions.length - 1;
  const { picked, own } = choiceOf(choices, question);
  const { Success, Warning } = Haptics.NotificationFeedbackType;
  return (
    <QuestionPanel
      title={question.question}
      line={hint}
      aside={
        questions.length > 1 ? `${at + 1} of ${questions.length}` : (question.header ?? undefined)
      }
      error={error ?? unreachable}
      actions={
        <>
          {allowSkip ? (
            <Button
              size="lg"
              variant="quiet"
              label="Skip"
              disabled={off}
              className="mr-auto"
              onPress={() => void send(skippedAnswer(engine), Warning)}
            />
          ) : null}
          {at > 0 ? (
            <Button
              size="lg"
              variant="quiet"
              label="Back"
              disabled={off}
              onPress={() => setAt(at - 1)}
            />
          ) : null}
          {last ? (
            <Button
              size="lg"
              variant="primary"
              label="Answer"
              busy={sending}
              disabled={off || !allAnswered(questions, choices)}
              onPress={() =>
                void send({ kind: "input", answer: engineAnswers(questions, choices) }, Success)
              }
            />
          ) : (
            <Button
              size="lg"
              variant="primary"
              label="Next"
              disabled={off || !answerOf(question, choices.get(question.question))}
              onPress={() => setAt(at + 1)}
            />
          )}
        </>
      }
    >
      <ScrollView bounces={false} keyboardShouldPersistTaps="handled" style={{ maxHeight: 300 }}>
        <View className="gap-2">
          {question.options.length ? (
            <ChoiceList
              label={question.question}
              multiple={question.multiple}
              options={question.options.map((option) => ({
                label: option.label,
                description:
                  option.description === option.label
                    ? undefined
                    : (option.description ?? undefined),
              }))}
              selected={picked}
              disabled={off}
              onSelect={(label) => setChoices(withPicked(choices, question, label))}
            />
          ) : null}
          {question.freeText || !question.options.length ? (
            <TextField
              label={question.options.length ? "Something else" : "Your answer"}
              value={!question.multiple && picked.length ? "" : own}
              editable={!off}
              onChangeText={(text) => setChoices(withOwn(choices, question, text))}
            />
          ) : null}
        </View>
      </ScrollView>
    </QuestionPanel>
  );
}
