import { putTurns, saveConversation } from "@misty/agent-kit/conversation/conversationsApi";
import {
  compactTurn,
  turnIsOver,
  turnStartedAt,
  type ConversationTurn,
} from "@misty/agent-kit/conversation/savedTurns";
import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@misty/agent-kit/engines/engineNames";
import { itemEvent } from "@misty/agent-kit/turns/recordedItems";
import {
  AgentLogo,
  BottomSheet,
  Button,
  Field,
  FormBody,
  Notice,
  OptionRow,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { useAgents } from "@/state/agentStore";
import { useDoing } from "@/state/asked";
import { server } from "@/state/server";
import { blankConversation, useStore } from "@/state/store";
import { newId } from "@/state/turnEvents";
import type { Conversation } from "@/state/types";
import { useWorkspaces } from "@/state/workspaceStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { WorkspaceOptions } from "@/features/build/workspaces/WorkspaceOptions";

function defaultForkTitle(sourceTitle: string): string {
  const trimmed = sourceTitle.trim();
  if (!trimmed) return "Fork";
  return trimmed.startsWith("Fork - ") ? trimmed : `Fork - ${trimmed}`;
}

function cloneTurnsUpTo(
  turns: readonly ConversationTurn[],
  atTurn: ConversationTurn | null,
  targetConversationId: string,
  targetWorkspaceId: string,
): ConversationTurn[] {
  const cutoff = atTurn
    ? turns.findIndex((item) => item.run.id === atTurn.run.id)
    : turns.length - 1;
  const chosen = (cutoff >= 0 ? turns.slice(0, cutoff + 1) : [...turns]).filter((turn) =>
    turnIsOver(turn.status),
  );
  return chosen.map((turn) => {
    const clonedRunId = newId();
    return {
      run: {
        ...turn.run,
        id: clonedRunId,
        session_id: targetConversationId,
        workspace_id: targetWorkspaceId,
      },
      events: turn.events.map((event) => {
        if (
          event.kind === itemEvent &&
          event.payload.item &&
          typeof event.payload.item === "object"
        ) {
          return {
            ...event,
            run_id: clonedRunId,
            payload: {
              ...event.payload,
              item: {
                ...(event.payload.item as Record<string, unknown>),
                turnId: clonedRunId,
                threadId: targetConversationId,
              },
            },
          };
        }
        return { ...event, run_id: clonedRunId };
      }),
      nextSeq: turn.nextSeq,
      status: turn.status,
    };
  });
}

export function ForkConversationSheet({
  open,
  conversation,
  atTurn,
  onClose,
  onForked,
}: {
  open: boolean;
  conversation: Conversation;
  atTurn: ConversationTurn | null;
  onClose: () => void;
  onForked: (id: string) => void;
}) {
  const { computers } = useStore();
  const workspaces = useWorkspaces();
  const navigation = useNavigation<PagesNavigation>();
  const { doing, problem, setProblem, run } = useDoing();

  const [title, setTitle] = useState("");
  const [pickedWorkspace, setPickedWorkspace] = useState(conversation.workspace_id);
  const [pickedEngine, setPickedEngine] = useState<EngineId>(conversation.engine_id);

  useEffect(() => {
    if (!open) return;
    setTitle(defaultForkTitle(conversation.title));
    setPickedWorkspace(conversation.workspace_id);
    setPickedEngine(conversation.engine_id);
    setProblem(undefined);
  }, [conversation.engine_id, conversation.title, conversation.workspace_id, open, setProblem]);

  const workspace = workspaces.find((item) => item.id === pickedWorkspace) ?? workspaces[0];
  const computer = computers.find((item) => item.id === workspace?.computerId);
  const agents = useAgents((state) => state.agents[computer?.id ?? ""]);
  const missing = (id: EngineId) =>
    agents?.value?.find((agent) => agent.id === id)?.installed === false;
  const engine = missing(pickedEngine) ? OFFERED_ENGINES.find((id) => !missing(id)) : pickedEngine;

  useEffect(() => {
    if (open && computer?.online) void useAgents.getState().loadAgents(computer.id);
  }, [computer?.id, computer?.online, open]);

  const submit = () => {
    if (!workspace || !engine || doing) return;
    const finalTitle = title.trim() || defaultForkTitle(conversation.title);
    const forkedId = newId();
    const sameWorkspace = workspace.id === conversation.workspace_id;
    const clonedTurns = cloneTurnsUpTo(conversation.turns, atTurn, forkedId, workspace.id);
    void run("fork", async () => {
      const saved = await saveConversation(
        server,
        forkedId,
        {
          workspace_id: workspace.id,
          ...(sameWorkspace && conversation.thread_id ? { thread_id: conversation.thread_id } : {}),
          device_id: workspace.computerId,
          engine_id: engine,
          title: finalTitle,
          status: "idle",
        },
        0,
      );
      if (clonedTurns.length) {
        await putTurns(
          server,
          forkedId,
          clonedTurns.map((turn) => ({
            id: turn.run.id,
            state: turn.status,
            startedAt: turnStartedAt(turn),
            document: JSON.stringify(compactTurn(turn)),
          })),
        );
      }
      const nextConversation: Conversation = {
        ...blankConversation(forkedId, workspace.id, workspace.computerId, engine, finalTitle),
        ...(saved ?? {}),
        engine_id: engine,
        turns: clonedTurns,
        queued: [],
        loaded: true,
      };
      useStore.setState((state) => ({
        conversations: [
          nextConversation,
          ...state.conversations.filter((item) => item.id !== forkedId),
        ],
      }));
      onClose();
      onForked(forkedId);
    });
  };

  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Fork conversation"
      footer={
        <View className="gap-2 pt-2">
          {problem ? <Notice tone="error" message={problem} /> : null}
          <Button
            size="lg"
            variant="primary"
            label="Fork"
            busy={Boolean(doing)}
            disabled={!workspace || !engine || Boolean(doing)}
            onPress={submit}
          />
        </View>
      }
    >
      <FormBody>
        <Field
          label="Title"
          value={title}
          maxLength={200}
          returnKeyType="done"
          onChangeText={setTitle}
        />
        <Text size="meta" tone="muted">
          Copies the conversation up to this reply into a new thread. The original conversation
          stays unchanged.
        </Text>
      </FormBody>
      <WorkspaceOptions
        picked={workspace?.id}
        onPick={setPickedWorkspace}
        asleep={(name) => `Waits for ${name}`}
        onAdd={() => {
          onClose();
          navigation.navigate("AddWorkspace");
        }}
      />
      <View accessibilityRole="radiogroup" accessibilityLabel="Agent" className="pb-2">
        <SectionHeading title="Agent" />
        {computer?.online && agents?.problem ? (
          <Notice tone="error" message={agents.problem} className="mx-3 mb-2" />
        ) : null}
        {workspace && !engine ? (
          <Notice
            message={`${computer?.name ?? "That computer"} has no agents yet. Install one on it first.`}
            className="mx-3 mb-2"
          />
        ) : null}
        {OFFERED_ENGINES.map((id) => (
          <OptionRow
            key={id}
            label={ENGINE_NAMES[id]}
            detail={
              missing(id) ? `Not installed on ${computer?.name ?? "that computer"}` : undefined
            }
            disabled={missing(id)}
            mark={<AgentLogo agent={id} />}
            selected={id === engine}
            onPress={() => setPickedEngine(id)}
          />
        ))}
      </View>
    </BottomSheet>
  );
}
