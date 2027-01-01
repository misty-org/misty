import { chatProof, proofOutput, runProofAgain, stopProof } from "@misty/agent-kit/build/proof";
import { Badge, Button, ButtonPair, EmptyState, IconButton, Notice, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Copy } from "lucide-react-native";
import { ScrollView, View } from "react-native";
import { useDoing } from "@/state/asked";
import type { Conversation } from "@/state/types";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { BuildList, BuildPage, useChatBuild } from "./BuildPage";
import { checkBadge, checkLine } from "./proofWords";

/** One command that ran as a check, with what it printed. */
export function ProofCheckScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ProofCheck">) {
  const { conversationId, checkId } = route.params;
  return (
    <BuildPage id={conversationId} title="Check" onBack={navigation.goBack}>
      {(conversation) => (
        <Check conversation={conversation} checkId={checkId} navigation={navigation} />
      )}
    </BuildPage>
  );
}

function Check({
  conversation,
  checkId,
  navigation,
}: {
  conversation: Conversation;
  checkId: string;
  navigation: PagesNavigation;
}) {
  const chat = { conversation: conversation.id };
  const { computer, asked } = useChatBuild(conversation, "proof", "proof", (host) =>
    chatProof(chat, host),
  );
  const { asked: output } = useChatBuild(conversation, "proof", `output ${checkId}`, (host) =>
    proofOutput({ ...chat, check_id: checkId }, host),
  );
  const { doing, problem, run } = useDoing();
  const known = asked.answer?.checks.find((item) => item.id === checkId);
  const act = (name: string, work: () => ReturnType<typeof chatProof>) =>
    run(name, async () => {
      asked.take(await work());
      output.reload();
    });
  return (
    <BuildList
      conversation={conversation}
      title={known?.label || "Check"}
      label="Reading the check"
      computer={computer}
      asked={asked}
      problem={problem}
      onBack={navigation.goBack}
    >
      {({ checks }) => {
        const check = checks.find((item) => item.id === checkId);
        if (!check) return <EmptyState title="This check was removed" />;
        return (
          <>
            <View className="gap-2 px-4">
              <Text mono selectable size="meta">
                {check.command}
              </Text>
              <View className="flex-row flex-wrap items-center gap-2">
                <Badge {...checkBadge(check)} />
                {check.exit_code === null ? null : <Badge label={`Exit code ${check.exit_code}`} />}
                {check.commit ? (
                  <Badge
                    label={`${check.commit.slice(0, 7)}${check.changed_files ? " and changes" : ""}`}
                  />
                ) : null}
              </View>
              <Text size="meta" tone={check.stale ? "waiting" : "muted"}>
                {checkLine(check)}
              </Text>
            </View>
            {output.problem && !output.answer ? (
              <Notice
                tone="error"
                message={output.problem}
                action={{ label: "Try again", onPress: output.reload }}
                className="mx-3"
              />
            ) : null}
            {output.answer ? (
              <View className="mx-3 overflow-hidden rounded-xl bg-row-hover">
                <View className="min-h-10 flex-row items-center justify-between pl-3">
                  <Text size="meta" tone="muted">
                    {output.answer.cut ? "The end of what it printed" : "What it printed"}
                  </Text>
                  <IconButton
                    label="Copy the output"
                    icon={Copy}
                    onPress={() => void Clipboard.setStringAsync(output.answer?.text ?? "")}
                  />
                </View>
                <ScrollView horizontal contentContainerClassName="px-3 pb-3">
                  <Text mono selectable size="meta">
                    {output.answer.text || "Nothing"}
                  </Text>
                </ScrollView>
              </View>
            ) : null}
            <ButtonPair className="px-3">
              {check.state === "running" ? (
                <Button
                  size="lg"
                  label="Stop"
                  busy={doing === "stop"}
                  disabled={Boolean(doing)}
                  onPress={() =>
                    void act("stop", () => stopProof({ ...chat, check_id: checkId }, computer?.id))
                  }
                />
              ) : (
                <Button
                  size="lg"
                  label="Run again"
                  busy={doing === "again"}
                  disabled={Boolean(doing)}
                  onPress={() =>
                    void act("again", () =>
                      runProofAgain({ ...chat, check_id: checkId }, computer?.id),
                    )
                  }
                />
              )}
            </ButtonPair>
          </>
        );
      }}
    </BuildList>
  );
}
