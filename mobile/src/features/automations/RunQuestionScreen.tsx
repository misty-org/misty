import {
  answerRun,
  waitingRuns,
  type QuestionField,
  type RunAnswer,
} from "@misty/agent-kit/build/triggers";
import {
  Button,
  ButtonPair,
  EmptyState,
  Field,
  FormBody,
  GroupRow,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Folder } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBuild } from "@/state/buildFollow";
import { useStore } from "@/state/store";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";

/** What a workflow's run waits for: a folder to work in, or whether to go on. */
export function RunQuestionScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "RunQuestion">) {
  const { computerId, run: runId, key } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const asked = useBuild(computer, "triggers", `question ${runId} ${key}`, async (host) => ({
    waiting: (await waitingRuns(host)).find(
      (item) => item.run === runId && item.question.key === key,
    ),
  }));
  const [values, setValues] = useState<Record<string, unknown>>({});
  const [note, setNote] = useState("");
  const { doing, problem, run } = useDoing();
  const send = (name: string, answer: RunAnswer) =>
    void run(name, async () => {
      await answerRun(runId, key, answer, computerId);
      navigation.goBack();
    });
  const folderAsked = asked.answer?.waiting?.question.kind === "folder";
  return (
    <AskedPage
      title={asked.answer?.waiting?.workflowName ?? "Question"}
      line={computer?.name}
      onBack={navigation.goBack}
      label="Reading the question"
      computer={computer}
      nowhere="Its computer was removed"
      asked={asked}
      problem={problem}
    >
      {({ waiting }) =>
        !waiting ? (
          <EmptyState title="It isn’t waiting any more" />
        ) : (
          <FormBody
            contentStyle={{ paddingTop: 13.5, paddingBottom: 18, gap: 16 }}
            footClassName="px-3"
            foot={
              folderAsked ? (
                <Button
                  size="lg"
                  label="Don’t start it"
                  busy={doing === "no"}
                  disabled={Boolean(doing)}
                  onPress={() => send("no", { approved: false })}
                />
              ) : (
                <ButtonPair>
                  {[
                    <Button
                      key="no"
                      size="lg"
                      label="Reject"
                      busy={doing === "no"}
                      disabled={Boolean(doing)}
                      onPress={() => send("no", { approved: false, note, values })}
                    />,
                    <Button
                      key="yes"
                      size="lg"
                      variant="primary"
                      label="Approve"
                      busy={doing === "yes"}
                      disabled={Boolean(doing)}
                      onPress={() => send("yes", { approved: true, note, values })}
                    />,
                  ]}
                </ButtonPair>
              )
            }
          >
            <View className="gap-2 px-4">
              <Text selectable>{waiting.question.message || "It asks whether to go on."}</Text>
              {waiting.question.display ? (
                <Text selectable tone="muted">
                  {waiting.question.display}
                </Text>
              ) : null}
            </View>
            {folderAsked ? (
              <RowGroup note="The agent starts in the folder you pick.">
                {(waiting.question.folders ?? []).map(({ path, name }) => (
                  <GroupRow
                    key={path}
                    icon={Folder}
                    label={name}
                    line={path}
                    acts
                    busy={doing === path}
                    disabled={Boolean(doing)}
                    onPress={() => send(path, { folder: path })}
                  />
                ))}
              </RowGroup>
            ) : (
              <>
                {(waiting.question.fields ?? []).map((field) => (
                  <Given
                    key={field.name}
                    field={field}
                    value={values[field.name] ?? field.value ?? ""}
                    onChange={(value) => setValues((now) => ({ ...now, [field.name]: value }))}
                  />
                ))}
                <View className="px-3">
                  <Field
                    label="Note"
                    hint="What it should know, if anything."
                    value={note}
                    onChangeText={setNote}
                    multiline
                  />
                </View>
              </>
            )}
          </FormBody>
        )
      }
    </AskedPage>
  );
}

function Given({
  field,
  value,
  onChange,
}: {
  field: QuestionField;
  value: unknown;
  onChange: (value: unknown) => void;
}) {
  if (field.type === "boolean")
    return (
      <RowGroup>
        <SwitchRow
          label={field.name}
          line={field.description}
          on={value === true || value === "true"}
          onChange={onChange}
        />
      </RowGroup>
    );
  const code = field.type === "json" || field.type === "list";
  return (
    <View className="px-3">
      <Field
        label={field.name}
        hint={field.description}
        value={String(value)}
        onChangeText={onChange}
        multiline={code || field.type === "text"}
        keyboardType={field.type === "number" ? "decimal-pad" : undefined}
        {...(code
          ? { autoCapitalize: "none" as const, autoCorrect: false, spellCheck: false }
          : {})}
      />
    </View>
  );
}
