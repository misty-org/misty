import {
  dismissMissed,
  missedStarts,
  replyDrafts,
  restoreMissed,
  runMissed,
  waitingRuns,
  type MissedStart,
} from "@misty/agent-kit/build/triggers";
import { ActionSheet, Button, EmptyState, GroupRow, IconButton, RowGroup } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { CircleQuestionMark, ExternalLink, Play, Plus, Reply, X, Zap } from "lucide-react-native";
import { useState } from "react";
import { ScrollView } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { useBuild } from "@/state/buildFollow";
import { reasonOf } from "@/state/reason";
import { openWebLink } from "@/state/webLink";
import { say } from "@/features/settings/notices/passing";
import { AskedPage } from "@/features/build/repository/AskedPage";
import { useComputerPick } from "@/app/shell/ComputerPick";
import type { Pages } from "@/app/shell/pages";
import { Part } from "@/features/build/chat_work/BuildPage";
import {
  atText,
  kindIcons,
  listWorkflows,
  missedKey,
  missedText,
  workflowLine,
} from "./automationWords";

/** What starts by itself on a computer, with everything there that waits for the person first. */
export function TriggersScreen({ route, navigation }: NativeStackScreenProps<Pages, "Triggers">) {
  const { computer, line, choose, sheet } = useComputerPick(route.params?.computerId);
  const { bottom } = useSafeAreaInsets();
  const asked = useBuild(computer, "triggers", "all", async (host) => {
    const [workflows, questions, drafts, missed] = await Promise.all([
      listWorkflows(host),
      waitingRuns(host),
      replyDrafts(host),
      missedStarts(host),
    ]);
    return { workflows, questions, drafts, missed };
  });
  const { doing, problem, setProblem, run } = useDoing();
  const [open, setOpen] = useState<MissedStart>();
  const host = computer?.id ?? "";

  const dismiss = (all: readonly MissedStart[]) => {
    const events = all.map(missedKey);
    void run("missed", async () => {
      await dismissMissed(events, host);
      asked.reload();
      say({
        id: "missed",
        message: events.length === 1 ? "Dismissed" : `Dismissed ${events.length}`,
        action: {
          label: "Undo",
          onPress: () =>
            void restoreMissed(events, host).then(asked.reload, (reason: unknown) =>
              say({ id: "missed", tone: "error", message: reasonOf(reason) }),
            ),
        },
      });
    });
  };
  const add = () => navigation.navigate("NewTrigger", { computerId: host });
  return (
    <>
      <AskedPage
        title="Automations"
        line={line}
        onBack={navigation.goBack}
        onPress={choose}
        label="Reading what starts by itself"
        computer={computer}
        nowhere="None of your computers has Misty yet"
        asked={asked}
        problem={problem}
        actions={<IconButton label="New automation" icon={Plus} onPress={add} />}
      >
        {({ workflows, questions, drafts, missed }) => (
          <ScrollView
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-2"
            contentContainerStyle={{ paddingBottom: bottom + 18, flexGrow: 1 }}
          >
            {questions.length ? (
              <Part title="Asks you" count={questions.length}>
                <RowGroup>
                  {questions.map(({ run: id, workflowName, question }) => (
                    <GroupRow
                      key={`${id} ${question.key}`}
                      icon={CircleQuestionMark}
                      label={workflowName}
                      line={question.message || "It asks whether to go on."}
                      lines={2}
                      onPress={() =>
                        navigation.navigate("RunQuestion", {
                          computerId: host,
                          run: id,
                          key: question.key,
                        })
                      }
                    />
                  ))}
                </RowGroup>
              </Part>
            ) : null}
            {drafts.length ? (
              <Part title="Answers to send" count={drafts.length}>
                <RowGroup>
                  {drafts.map((draft) => (
                    <GroupRow
                      key={draft.id}
                      icon={Reply}
                      label={draft.title}
                      line={
                        draft.why ?? `For ${draft.placeName ?? draft.place}, ${atText(draft.at)}`
                      }
                      lines={2}
                      onPress={() =>
                        navigation.navigate("ReplyDraft", { computerId: host, id: draft.id })
                      }
                    />
                  ))}
                </RowGroup>
              </Part>
            ) : null}
            {missed.length ? (
              <Part title="Missed" count={missed.length}>
                <RowGroup note="It passed while the computer was off, or it couldn’t start. Nothing here runs by itself.">
                  {missed.map((item) => (
                    <GroupRow
                      key={`${item.workflowId} ${item.block} ${item.key}`}
                      label={item.workflowName}
                      line={[missedText(item), item.why].filter(Boolean).join(". ")}
                      lines={3}
                      onPress={() => setOpen(item)}
                    />
                  ))}
                </RowGroup>
                {missed.length > 1 ? (
                  <Button
                    size="lg"
                    label="Dismiss all"
                    busy={doing === "missed"}
                    disabled={Boolean(doing)}
                    className="mx-3 mt-2"
                    onPress={() => dismiss(missed)}
                  />
                ) : null}
              </Part>
            ) : null}
            {workflows.length ? (
              <Part title="Workflows" count={workflows.length}>
                <RowGroup>
                  {workflows.map((item) => (
                    <GroupRow
                      key={item.id}
                      icon={
                        kindIcons[
                          item.listens[0] ?? (item.nextRunAt ? "schedule" : "chat_trigger")
                        ] ?? Zap
                      }
                      label={item.name || "Untitled"}
                      line={workflowLine(item)}
                      lines={2}
                      onPress={() =>
                        navigation.navigate("Trigger", { computerId: host, workflowId: item.id })
                      }
                    />
                  ))}
                </RowGroup>
              </Part>
            ) : (
              <EmptyState
                title="Nothing starts by itself yet"
                line="Let an agent start when something happens in GitHub, Linear, Slack or Sentry, or at set times."
                action={{ label: "New automation", onPress: add }}
              />
            )}
          </ScrollView>
        )}
      </AskedPage>
      {sheet(() => setProblem(undefined))}
      <ActionSheet
        open={Boolean(open)}
        onClose={() => setOpen(undefined)}
        label="Missed start"
        rows={
          open
            ? [
                ...(open.canRun
                  ? [
                      {
                        label: "Run it now",
                        icon: Play,
                        onPress: () =>
                          void run("missed", async () => {
                            await runMissed([missedKey(open)], host);
                            asked.reload();
                          }),
                      },
                    ]
                  : []),
                ...(open.url
                  ? [
                      {
                        label: "Open where it happened",
                        icon: ExternalLink,
                        onPress: () => void run("link", () => openWebLink(open.url ?? "")),
                      },
                    ]
                  : []),
                { label: "Dismiss", icon: X, onPress: () => dismiss([open]) },
              ]
            : []
        }
      />
    </>
  );
}
