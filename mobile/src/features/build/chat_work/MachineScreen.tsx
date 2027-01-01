import {
  chatPlace,
  machinePicture,
  machineState,
  sleepMachine,
  startMachine,
  type MachineState,
} from "@misty/agent-kit/build/machines";
import {
  Badge,
  Button,
  EmptyState,
  GroupRow,
  Notice,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useIsFocused } from "@react-navigation/native";
import { useEffect, useState } from "react";
import { Image, View } from "react-native";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import type { Conversation } from "@/state/types";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { BuildList, BuildPage, useChatBuild } from "./BuildPage";
import { sizeName, stageWords } from "./machineWords";

type Picture = NonNullable<Awaited<ReturnType<typeof machinePicture>>["picture"]>;

/** The small computer a chat has for itself: how it is, putting it to sleep, and what is on its screen. */
export function MachineScreen({ route, navigation }: NativeStackScreenProps<Pages, "ChatMachine">) {
  return (
    <BuildPage id={route.params.conversationId} title="Its own computer" onBack={navigation.goBack}>
      {(conversation) => <Machine conversation={conversation} navigation={navigation} />}
    </BuildPage>
  );
}

function Machine({
  conversation,
  navigation,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  const chat = { conversation: conversation.id };
  const { computer, asked } = useChatBuild(conversation, "machines", "machine", async (host) => {
    const [{ place }, state] = await Promise.all([chatPlace(chat, host), machineState(chat, host)]);
    return { place, state };
  });
  const { doing, problem, run } = useDoing();
  const change = (name: string, work: () => Promise<MachineState>) =>
    void run(name, async () => asked.take({ place: "machine", state: await work() }));
  return (
    <BuildList
      conversation={conversation}
      title="Its own computer"
      label="Reading how it is"
      computer={computer}
      asked={asked}
      problem={problem}
      onBack={navigation.goBack}
    >
      {({ place, state }) => {
        if (place !== "machine")
          return (
            <EmptyState
              title="This chat has no computer of its own"
              line={`It works on ${computer?.name ?? "its computer"} itself.`}
            />
          );
        const { title, short, line, tone } = stageWords(state);
        const on = state.stage === "running" || state.stage === "setting_up";
        const starts =
          state.stage === "sleeping" ||
          state.stage === "stopped" ||
          state.stage === "failed" ||
          state.stage === "none";
        return (
          <>
            {state.available ? null : (
              <Notice
                tone="error"
                message={state.reason || `${computer?.name ?? "That computer"} can’t run one.`}
                className="mx-3"
              />
            )}
            <View className="gap-1.5 px-4">
              <View className="flex-row items-center gap-2">
                <Text weight="semibold" tone="bright">
                  {title}
                </Text>
                <Badge label={short} tone={tone} />
              </View>
              {line ? (
                <Text size="meta" tone="muted">
                  {line}
                </Text>
              ) : null}
            </View>
            {state.missing.length ? (
              <Notice
                message={`Couldn’t be brought back: ${state.missing.join(", ")}`}
                className="mx-3"
              />
            ) : null}
            <RowGroup
              note={`Setup commands, secret values and the addresses it may reach are approved on ${computer?.name ?? "the computer"} itself.`}
            >
              <GroupRow
                label="Size"
                value={
                  state.grew_from
                    ? `${sizeName[state.size]}, was ${sizeName[state.grew_from]}`
                    : sizeName[state.size]
                }
              />
              <GroupRow label="Runs on" value={computer?.name} />
              {state.taken_over ? <GroupRow label="You have taken over its screen" /> : null}
            </RowGroup>
            {starts && state.available ? (
              <Button
                size="lg"
                variant="primary"
                label={state.stage === "failed" ? "Try again" : "Start"}
                busy={doing === "start"}
                disabled={Boolean(doing)}
                className="mx-3"
                onPress={() => change("start", () => startMachine(chat, computer?.id))}
              />
            ) : null}
            {on ? (
              <Button
                size="lg"
                label="Put it to sleep"
                busy={doing === "sleep"}
                disabled={Boolean(doing)}
                className="mx-3"
                onPress={() => change("sleep", () => sleepMachine(chat, computer?.id))}
              />
            ) : null}
            {on && computer?.online ? (
              <Watch conversationId={conversation.id} computerId={computer.id} />
            ) : null}
          </>
        );
      }}
    </BuildList>
  );
}

/** Its screen, only while the person asks for it. */
function Watch({ conversationId, computerId }: { conversationId: string; computerId: string }) {
  const [watching, setWatching] = useState(false);
  const [picture, setPicture] = useState<Picture | null>();
  const [problem, setProblem] = useState<string>();
  const focused = useIsFocused();
  useEffect(() => {
    if (!watching || !focused) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    // The next picture is asked for once the last one is here, so a slow line doesn't pile them up.
    const next = async () => {
      try {
        const answer = await machinePicture({ conversation: conversationId }, computerId);
        if (stopped) return;
        setPicture(answer.picture);
        setProblem(undefined);
      } catch (reason) {
        if (!stopped) setProblem(reasonOf(reason));
      }
      if (!stopped) timer = setTimeout(() => void next(), 3000);
    };
    void next();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [computerId, conversationId, focused, watching]);
  return (
    <View className="gap-3">
      <RowGroup>
        <SwitchRow
          label="Watch its screen"
          on={watching}
          onChange={(on) => {
            setWatching(on);
            if (!on) setPicture(undefined);
          }}
        />
      </RowGroup>
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      {watching && picture ? (
        <View className="mx-3 overflow-hidden rounded-xl bg-row-hover">
          <Image
            accessibilityLabel="Its screen"
            source={{ uri: `data:${picture.type};base64,${picture.data}` }}
            resizeMode="contain"
            style={{ width: "100%", aspectRatio: picture.width / Math.max(1, picture.height) }}
          />
        </View>
      ) : watching && picture === null ? (
        <Text tone="muted" className="px-4">
          Nothing is on its screen yet.
        </Text>
      ) : null}
    </View>
  );
}
