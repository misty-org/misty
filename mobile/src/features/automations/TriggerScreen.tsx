import {
  listTriggers,
  pauseTriggered,
  removeTriggered,
  runTriggered,
} from "@misty/agent-kit/build/triggers";
import {
  Button,
  ButtonPair,
  ConfirmSheet,
  EmptyState,
  GroupRow,
  Notice,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { ScrollView } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { useBuild } from "@/state/buildFollow";
import { useStore } from "@/state/store";
import { say } from "@/features/settings/notices/passing";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { Part } from "@/features/build/chat_work/BuildPage";
import {
  atText,
  eventName,
  kindIcons,
  kindNames,
  listWorkflows,
  workflowLine,
  workflowRuns,
} from "./automationWords";

const states: Record<string, string> = {
  running: "Running",
  waiting: "Waits",
  done: "Done",
  failed: "Failed",
  cancelled: "Stopped",
};

/** One workflow: what starts it, what it did last, and whether it goes on. */
export function TriggerScreen({ route, navigation }: NativeStackScreenProps<Pages, "Trigger">) {
  const { computerId, workflowId, why } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const conversations = useStore((state) => state.conversations);
  const { bottom } = useSafeAreaInsets();
  const asked = useBuild(computer, "triggers", workflowId, async (host) => {
    const [workflows, triggers, runs] = await Promise.all([
      listWorkflows(host),
      listTriggers(host),
      workflowRuns(workflowId, host),
    ]);
    return {
      workflow: workflows.find((item) => item.id === workflowId),
      triggers: triggers.filter((item) => item.workflowId === workflowId),
      runs,
    };
  });
  const { doing, problem, run } = useDoing();
  const [removing, setRemoving] = useState(false);
  const name = asked.answer?.workflow?.name || "Automation";
  const where = computer?.name ?? "that computer";
  return (
    <AskedPage
      title={name}
      line={computer?.name}
      onBack={navigation.goBack}
      label="Reading the automation"
      computer={computer}
      nowhere="Its computer was removed"
      asked={asked}
      problem={problem}
    >
      {({ workflow, triggers, runs }) =>
        !workflow ? (
          <EmptyState title={`It isn’t on ${where} any more`} />
        ) : (
          <ScrollView
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-3"
            contentContainerStyle={{ paddingBottom: bottom + 18, flexGrow: 1 }}
          >
            {workflow.live === null ? (
              <Notice
                message={`${why ? `It isn’t on yet. ${why}` : "It is off."} Finish it and turn it on under Automations on ${where}.`}
                className="mx-3"
              />
            ) : null}
            {workflow.trouble ? (
              <Notice tone="error" message={workflow.trouble} className="mx-3" />
            ) : null}
            {workflow.description ? (
              <Text tone="muted" className="px-4">
                {workflow.description}
              </Text>
            ) : null}
            {workflow.live === null ? null : (
              <RowGroup
                note={workflow.paused ? "Nothing starts it while it is paused." : undefined}
              >
                <SwitchRow
                  label="On"
                  line={workflowLine(workflow)}
                  lines={2}
                  on={!workflow.paused}
                  disabled={Boolean(doing)}
                  onChange={(on) =>
                    void run("pause", async () => {
                      await pauseTriggered(workflowId, !on, computerId);
                      asked.reload();
                    })
                  }
                />
              </RowGroup>
            )}
            {triggers.map((trigger) => (
              <Part key={trigger.block} title={`Starts from ${kindNames[trigger.kind]}`}>
                <RowGroup note={people(trigger.kind, trigger.people.length)}>
                  <GroupRow
                    icon={kindIcons[trigger.kind]}
                    label={eventName(trigger.kind, trigger.event)}
                  />
                  {trigger.accountName ? (
                    <GroupRow label="Account" value={trigger.accountName} />
                  ) : null}
                  {trigger.people.length ? (
                    <GroupRow label="Who can start it" line={trigger.people.join(", ")} lines={4} />
                  ) : null}
                  {trigger.lookedAt ? (
                    <GroupRow label="Looked last" value={atText(trigger.lookedAt)} />
                  ) : null}
                  {trigger.lastAt ? (
                    <GroupRow label="Started last" value={atText(trigger.lastAt)} />
                  ) : null}
                </RowGroup>
              </Part>
            ))}
            {runs.length ? (
              <Part title="Last runs">
                <RowGroup>
                  {runs.map((item) => {
                    const chat = conversations.find(({ id }) => item.chats.includes(id));
                    return (
                      <GroupRow
                        key={item.id}
                        label={item.event || atText(item.startedAt)}
                        line={item.error ?? (item.event ? atText(item.startedAt) : undefined)}
                        lines={2}
                        value={states[item.status] ?? item.status}
                        tone={item.status === "failed" ? "danger" : undefined}
                        onPress={
                          chat
                            ? () => navigation.navigate("Conversation", { id: chat.id })
                            : undefined
                        }
                      />
                    );
                  })}
                </RowGroup>
              </Part>
            ) : null}
            {workflow.live === null ? null : (
              <ButtonPair className="px-3">
                {[
                  <Button
                    key="remove"
                    size="lg"
                    label="Turn off for good"
                    disabled={Boolean(doing)}
                    onPress={() => setRemoving(true)}
                  />,
                  <Button
                    key="run"
                    size="lg"
                    variant="primary"
                    label="Run now"
                    busy={doing === "run"}
                    disabled={Boolean(doing)}
                    onPress={() =>
                      void run("run", async () => {
                        await runTriggered(workflowId, computerId);
                        asked.reload();
                        say({ id: `run ${workflowId}`, message: `${name} is running` });
                      })
                    }
                  />,
                ]}
              </ButtonPair>
            )}
            <ConfirmSheet
              open={removing}
              onClose={() => setRemoving(false)}
              title={`Turn off ${name}?`}
              body={`Nothing starts it any more. It stays under Automations on ${where}, where you can turn it on again. To stop it for a while, use the switch instead.`}
              confirm="Turn off"
              onConfirm={async () => {
                await removeTriggered(workflowId, computerId);
                asked.reload();
              }}
            />
          </ScrollView>
        )
      }
    </AskedPage>
  );
}

/** Whom it listens to. An error of Sentry's or a chat of the person's own comes from nobody else. */
const people = (kind: string, count: number) =>
  kind === "sentry_trigger" || kind === "chat_trigger" || count
    ? undefined
    : "Only what you do yourself starts it. To let others, name them on the computer.";
