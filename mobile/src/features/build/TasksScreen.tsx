import { helperName, helperSteps, helperWords } from "@misty/agent-kit/turns/turnBody";
import { helperEnded, type TurnHelper } from "@misty/agent-kit/turns/turnItems";
import {
  EmptyState,
  PageHeader,
  SectionHeading,
  Text,
  ToolList,
  ToolRow,
  type ToolRowState,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useEffect, useMemo } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useStore } from "@/state/store";
import { readTurn } from "@/state/turnReading";
import type { Conversation } from "@/state/types";
import type { Pages } from "@/app/shell/pages";
import { HelperBody } from "./HelperBody";

const states: Record<TurnHelper["state"], ToolRowState> = {
  working: "running",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
};

/** What an agent's helpers do and did in all the turns read here, the newest first. */
export function backgroundWork({ turns }: Pick<Conversation, "turns">) {
  const all = turns
    .flatMap((turn) =>
      (readTurn(turn).view?.helpers ?? []).map((helper) => ({ helper, runId: turn.run.id })),
    )
    .reverse();
  const last = turns.at(-1);
  return {
    running: all.filter(({ helper }) => !helperEnded(helper.state)),
    ended: all.filter(({ helper }) => helperEnded(helper.state)),
    /** Commands the agent left running. */
    commands: (last && readTurn(last).view?.background) || 0,
  };
}

export function TasksScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "BackgroundTasks">) {
  const conversation = useStore((state) =>
    state.conversations.find((item) => item.id === route.params.id),
  );
  const { bottom } = useSafeAreaInsets();
  useEffect(() => void useStore.getState().load(route.params.id), [route.params.id]);
  const { running, ended, commands } = useMemo(
    () => backgroundWork(conversation ?? { turns: [] }),
    [conversation],
  );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Background tasks" line={conversation?.title} onBack={navigation.goBack} />
      {!conversation ? (
        <EmptyState title="This conversation was archived" />
      ) : !running.length && !ended.length && !commands ? (
        <EmptyState title="Nothing is running in the background" />
      ) : (
        <ScrollView
          className="flex-1"
          contentContainerClassName="gap-4 pt-2"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
        >
          {running.length || commands ? (
            <View className="gap-1">
              <SectionHeading title="Running" count={running.length + commands} />
              {commands ? (
                <Text
                  size="meta"
                  tone="muted"
                  className="px-4"
                >{`${commands === 1 ? "1 command" : `${commands} commands`} the agent left running`}</Text>
              ) : null}
              <Rows tasks={running} />
            </View>
          ) : null}
          {ended.length ? (
            <View className="gap-1">
              <SectionHeading title="Finished" count={ended.length} />
              <Rows tasks={ended} />
            </View>
          ) : null}
        </ScrollView>
      )}
    </View>
  );
}

function Rows({ tasks }: { tasks: { helper: TurnHelper; runId: string }[] }) {
  if (!tasks.length) return null;
  return (
    <View className="px-3">
      <ToolList>
        {tasks.map(({ helper, runId }) => (
          <ToolRow
            // An agent can use the same id again in another turn.
            key={`${runId} ${helper.id}`}
            kind="agent"
            name={helperWords[helper.state]}
            target={helperName(helper)}
            end={helperSteps(helper)}
            state={states[helper.state]}
          >
            <HelperBody helper={helper} />
          </ToolRow>
        ))}
      </ToolList>
    </View>
  );
}
