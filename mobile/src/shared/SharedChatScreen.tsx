import { engineName } from "@misty/work/engines/engine_names";
import { memberOf, type SharedTurn, type SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { questionWaiting } from "@misty/work/turns/turn_view";
import { Button, EmptyState, KeyboardPage, keyboardDismissMode, Notice, PageHeader, PaneLoading, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useEffect, useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { Face } from "@/chats/Face";
import { useAgents } from "@/model/agent_store";
import { useDoing } from "@/model/asked";
import { me } from "@/model/chat_store";
import { useOnScreen } from "@/model/on_screen";
import { useShared } from "@/model/shared_store";
import { chatOrder, turnOfShared } from "@/model/shared_turns";
import { useStore } from "@/model/store";
import { readTurn } from "@/model/turn_reading";
import { MessageBox } from "@/shell/MessageBox";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { ApprovalAsk, QuestionAsk } from "@/work/Asks";
import { Closed } from "@/work/Closed";
import { Turn } from "@/work/Turn";
import { useFollowing } from "@/work/use_following";
import { nameTo, usePersonOf } from "./people";
import { SharedFaces } from "./SharedFaces";
import { SharedQueue } from "./SharedQueue";
import { Stopped } from "./Stopped";
import { useSharedWorkspace } from "./use_shared";

/** One chat of a shared workspace. Everyone reads it, and whoever finished joining writes in it. */
export function SharedChatScreen({ route, navigation }: NativeStackScreenProps<Pages, "SharedChat">) {
  const { spaceId, workspaceId, id } = route.params;
  const { workspace, loaded, problem } = useSharedWorkspace(spaceId, workspaceId);
  if (workspace) return <Opened key={workspaceId} workspace={workspace} chatId={id} navigation={navigation} onStarted={(chatId) => navigation.setParams({ id: chatId })} />;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Chat" onBack={navigation.goBack} />
      {loaded ? <EmptyState title="This workspace isn’t available" line="It was removed, or you aren’t in its Space anymore." /> : <PaneLoading label="Opening the chat" problem={problem} onRetry={() => void useShared.getState().load(spaceId)} />}
    </View>
  );
}

const noTurns: SharedTurn[] = [];

function Opened({ workspace, chatId, navigation, onStarted }: { workspace: SharedWorkspace; chatId?: string; navigation: PagesNavigation; onStarted: (chatId: string) => void }) {
  const { id: workspaceId, space_id: spaceId } = workspace;
  const chat = useShared((state) => state.chats[workspaceId]?.find((item) => item.id === chatId));
  const read = useShared((state) => (chatId ? state.turns[chatId] : undefined));
  const unread = useShared((state) => (chatId ? state.problems[chatId] : undefined));
  const queue = useShared((state) => state.queue[workspaceId]) ?? noTurns;
  const { loadTurns, loadOlder, ask, cancel, answerTurn } = useShared.getState();
  const computers = useStore((state) => state.computers);
  const personOf = usePersonOf();
  const { doing, problem, run } = useDoing();
  const [older, setOlder] = useState(false);
  useOnScreen("shared chat", chatId);
  useEffect(() => {
    if (chatId) void loadTurns(spaceId, workspaceId, chatId);
  }, [chatId, loadTurns, spaceId, workspaceId]);

  const turns = useMemo(() => chatOrder(read?.turns ?? []), [read]);
  const following = useFollowing(`${turns.length}:${read?.change ?? 0}`);
  const mine = memberOf(workspace, me);
  const archived = Boolean(workspace.archived_at);
  const running = queue.find((turn) => turn.state === "running");
  const activeTurn = turns.find((turn) => turn.state === "running") ?? (running?.chat_id === chatId ? running : undefined);
  const myRunning = activeTurn && activeTurn.user_id === me ? activeTurn : undefined;
  const activeReading = myRunning ? readTurn(turnOfShared(myRunning, personOf(myRunning.user_id).name)) : undefined;
  const approval = activeReading?.live ? activeReading.body.approvals[0] : undefined;
  const question = activeReading?.live ? activeReading.view?.questions.find(questionWaiting) : undefined;
  const turnComputer = myRunning ? computers.find((item) => item.id === myRunning.device_id) : undefined;
  const turnComputerName = turnComputer?.name ?? mine?.device_name ?? "Your computer";
  const unreachable =
    myRunning && !turnComputer?.online
      ? `${turnComputerName} is asleep or offline. You can answer when it’s back.`
      : undefined;
  const askPanel =
    myRunning && approval ? (
      <ApprovalAsk
        key={approval.requestId}
        item={approval}
        unreachable={unreachable}
        onAnswer={(said) => answerTurn(workspace, myRunning, approval.requestId, said)}
      />
    ) : myRunning && question ? (
      <QuestionAsk
        key={question.requestId}
        item={question}
        engine={myRunning.engine_id || workspace.engine_id}
        unreachable={unreachable}
        onAnswer={(said) => answerTurn(workspace, myRunning, question.requestId, said)}
      />
    ) : null;
  const agent = engineName(workspace.engine_id);

  const draft = `shared:${chatId ?? workspaceId}`;
  const text = useAgents((state) => state.drafts[draft] ?? "");
  const { write } = useAgents.getState();
  const send = () => {
    const said = text.trim();
    if (!said || doing) return;
    following.follow();
    write(draft, "");
    void run("send", async () => {
      try {
        const to = await ask(workspace, chatId, said);
        if (to === chatId) return;
        onStarted(to);
        void loadTurns(spaceId, workspaceId, to);
      } catch (reason) {
        // What was typed meanwhile stays under it.
        write(draft, [said, useAgents.getState().drafts[draft]].filter(Boolean).join("\n\n"));
        throw reason;
      }
    });
  };
  const showEarlier = () => {
    if (!chatId) return;
    setOlder(true);
    following.hold();
    void run("older", () => loadOlder(spaceId, workspaceId, chatId)).finally(() => setOlder(false));
  };
  const openWorkspace = () => navigation.popTo("SharedWorkspace", { spaceId, id: workspaceId });
  const queued = queue.some((turn) => turn.state === "queued");
  const prompt = running || queued ? `Message ${agent}. It runs when it is its turn` : `Message ${agent}`;

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={chat?.title || "New chat"}
        line={running ? `Runs for ${running.user_id === me ? "you" : personOf(running.user_id).name}` : workspace.name}
        onBack={navigation.goBack}
        onPress={openWorkspace}
        actions={<SharedFaces workspace={workspace} size="sm" />}
      />
      <KeyboardPage
        reading
        foot={
          <View className="gap-2">
            {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
            <Stopped workspace={workspace} />
            <SharedQueue workspace={workspace} chatId={chatId} onShowChat={(to) => navigation.push("SharedChat", { spaceId, workspaceId, id: to })} />
            {askPanel ?? (archived ? (
              <Closed line="This workspace is archived. You can still read it." />
            ) : mine?.ready ? (
              <MessageBox
                value={text}
                onChangeText={(next) => write(draft, next)}
                prompt={prompt}
                held={Boolean(doing)}
                onSend={send}
                onStop={running ? () => void run("stop", () => cancel(workspace, running.id)) : undefined}
              />
            ) : (
              <Closed line={mine?.device_id ? `Finish joining on ${mine.device_name || "your computer"} to send messages. Until then you can read along.` : "Join this workspace to send messages. Until then you can read along."} action={{ label: mine ? "What is left" : "Join", onPress: openWorkspace }} />
            ))}
          </View>
        }
      >
        {chatId && !read ? (
          <PaneLoading label="Loading the chat" problem={unread} onRetry={() => void loadTurns(spaceId, workspaceId, chatId)} />
        ) : !turns.length ? (
          <EmptyState title={workspace.name} line="Everyone in the Space can read what is said here. Each message runs on its sender’s own computer." />
        ) : (
          <ScrollView
            {...following.props}
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-6 px-4 py-4"
            keyboardDismissMode={keyboardDismissMode}
            keyboardShouldPersistTaps="handled"
          >
            {read?.hasOlder ? <Button variant="quiet" label="Show earlier messages" className="self-center" busy={older} onPress={showEarlier} /> : null}
            {turns.map((turn) => {
              const person = personOf(turn.user_id);
              return (
                <View key={turn.id} className="gap-2">
                  <View className="flex-row items-center justify-end gap-2">
                    <Text size="meta" tone="muted">{nameTo(person)}</Text>
                    <Face person={person} size="xs" />
                  </View>
                  <Turn turn={turnOfShared(turn, person.name)} />
                </View>
              );
            })}
          </ScrollView>
        )}
      </KeyboardPage>
    </View>
  );
}
