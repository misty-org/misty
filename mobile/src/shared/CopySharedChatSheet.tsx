import { putTurns, saveConversation } from "@misty/agent-kit/conversation/conversationsApi";
import {
  compactTurn,
  turnIsOver,
  turnStartedAt,
  type ConversationTurn,
  type TurnStatus,
} from "@misty/agent-kit/conversation/savedTurns";
import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@misty/agent-kit/engines/engineNames";
import type { SharedChat, SharedTurn, SharedWorkspace } from "@misty/together/sharedWorkspaces";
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
import { useEffect, useMemo, useRef, useState } from "react";
import { View } from "react-native";
import { useAgents } from "@/state/agentStore";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { server } from "@/state/server";
import { chatOrder, turnOfShared } from "@/state/sharedTurns";
import { blankConversation, useStore } from "@/state/store";
import { newId } from "@/state/turnEvents";
import type { Conversation } from "@/state/types";
import type { PagesNavigation } from "@/app/shell/pages";
import { usePersonOf } from "./people";

function defaultCopyTitle(chat: SharedChat | undefined, workspace: SharedWorkspace): string {
  const cleanChat = chat?.title.trim() ?? "";
  const base = cleanChat && cleanChat.toLowerCase() !== "new chat" ? cleanChat : workspace.name;
  const prefixed = base.startsWith("Copy of ") ? base : `Copy of ${base}`;
  return prefixed.slice(0, 120);
}

function terminalStatus(status: TurnStatus): TurnStatus {
  return turnIsOver(status) ? status : "canceled";
}

function snapshotSharedTurns(params: {
  workspace: SharedWorkspace;
  chat: SharedChat | undefined;
  turns: readonly SharedTurn[];
  nameOf: (userId: string) => string;
  targetConversationId: string;
  targetWorkspaceId: string;
  provenance?: string;
}): ConversationTurn[] {
  const { workspace, chat, turns, nameOf, targetConversationId, targetWorkspaceId, provenance } =
    params;
  const ordered = chatOrder(turns);
  const chatName = chat?.title.trim() || "Chat";
  const header =
    provenance?.trim() ||
    `Copied from shared workspace “${workspace.name}” (${chatName}, branch ${workspace.branch}). Private continuation — nothing here is shared back.`;

  return ordered.map((sharedTurn, index) => {
    const senderName = sharedTurn.user_id === me ? "You" : nameOf(sharedTurn.user_id);
    const base = turnOfShared(sharedTurn, senderName);
    const clonedRunId = newId();
    const rawPrompt = base.run.prompt.trim();
    const attributed =
      sharedTurn.user_id && sharedTurn.user_id !== me && rawPrompt
        ? `[${senderName}]: ${rawPrompt}`
        : rawPrompt;
    const prompt = index === 0 ? (attributed ? `${header}\n\n${attributed}` : header) : attributed;
    const status = terminalStatus(base.status);
    const events = base.events.map((event) => {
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
    });
    const hasTerminal = events.some(
      (event) => event.kind === "completed" || event.kind === "failed" || event.kind === "canceled",
    );
    let nextSeq = base.nextSeq;
    if (!hasTerminal) {
      events.push({
        run_id: clonedRunId,
        seq: nextSeq,
        kind: status === "completed" ? "completed" : status === "canceled" ? "canceled" : "failed",
        timestamp: sharedTurn.finished_at || events.at(-1)?.timestamp || sharedTurn.created_at,
        payload: {},
      });
      nextSeq += 1;
    }
    return {
      run: {
        ...base.run,
        id: clonedRunId,
        owner_user_id: me,
        session_id: targetConversationId,
        workspace_id: targetWorkspaceId,
        device_id: undefined,
        prompt,
        by_itself: undefined,
      },
      events,
      nextSeq,
      status,
    };
  });
}

interface CopySharedChatSheetProps {
  open: boolean;
  workspace: SharedWorkspace;
  chat: SharedChat | undefined;
  turns: readonly SharedTurn[];
  provenance?: string;
  onClose: () => void;
  onCopied: (conversationId: string) => void;
}

/**
 * Copies a shared workspace chat into a new private personal conversation on one of the user's
 * online computers. Never modifies the shared workspace or falls back to an offline computer.
 */
export function CopySharedChatSheet({
  open,
  workspace,
  chat,
  turns,
  provenance,
  onClose,
  onCopied,
}: CopySharedChatSheetProps) {
  const computers = useStore((state) => state.computers);
  const allWorkspaces = useStore((state) => state.workspaces);
  const personOf = usePersonOf();
  const navigation = useNavigation<PagesNavigation>();
  const { doing, problem, setProblem, run } = useDoing();

  const onlineComputers = useMemo(() => computers.filter((item) => item.online), [computers]);
  const onlineComputerById = useMemo(
    () => new Map(onlineComputers.map((item) => [item.id, item])),
    [onlineComputers],
  );
  const onlineWorkspaces = useMemo(
    () =>
      allWorkspaces.filter((item) => !item.leftSpace && onlineComputerById.has(item.computerId)),
    [allWorkspaces, onlineComputerById],
  );

  const defaultEngine = useMemo((): EngineId => {
    const match = OFFERED_ENGINES.find((id) => id === workspace.engine_id);
    return match ?? OFFERED_ENGINES[0] ?? "claude";
  }, [workspace.engine_id]);

  const [title, setTitle] = useState("");
  const [pickedWorkspaceId, setPickedWorkspaceId] = useState<string>();
  const [pickedEngine, setPickedEngine] = useState<EngineId>(defaultEngine);
  const wasOpenRef = useRef(false);

  useEffect(() => {
    const justOpened = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (!justOpened) return;
    setTitle(defaultCopyTitle(chat, workspace));
    setPickedWorkspaceId((current) =>
      current && onlineWorkspaces.some((item) => item.id === current)
        ? current
        : onlineWorkspaces[0]?.id,
    );
    setPickedEngine(defaultEngine);
    setProblem(undefined);
  }, [chat, defaultEngine, onlineWorkspaces, open, setProblem, workspace]);

  const targetWorkspace =
    onlineWorkspaces.find((item) => item.id === pickedWorkspaceId) ?? onlineWorkspaces[0];
  const targetComputer = targetWorkspace
    ? onlineComputerById.get(targetWorkspace.computerId)
    : undefined;

  const agents = useAgents((state) => state.agents[targetComputer?.id ?? ""]);
  const missing = (id: EngineId) =>
    agents?.value?.find((agent) => agent.id === id)?.installed === false;
  const engine = missing(pickedEngine) ? OFFERED_ENGINES.find((id) => !missing(id)) : pickedEngine;

  useEffect(() => {
    if (open && targetComputer?.online) {
      void useAgents.getState().loadAgents(targetComputer.id);
    }
  }, [open, targetComputer?.id, targetComputer?.online]);

  const offlineMessage = useMemo(() => {
    if (onlineComputers.length > 0) return "";
    if (!computers.length) {
      return "Connect one of your computers to Misty first to copy this chat and continue privately.";
    }
    const names = computers.map((item) => item.name).join(", ");
    return `None of your computers are online right now (${names}). Turn one on to copy this chat and continue privately.`;
  }, [computers, onlineComputers.length]);

  const canSubmit = Boolean(targetWorkspace && targetComputer?.online && engine && !doing);

  const submit = () => {
    if (!canSubmit || !targetWorkspace || !engine) return;
    const finalTitle = title.trim() || defaultCopyTitle(chat, workspace);
    const copiedId = newId();
    const clonedTurns = snapshotSharedTurns({
      workspace,
      chat,
      turns,
      nameOf: (uid) => personOf(uid).name,
      targetConversationId: copiedId,
      targetWorkspaceId: targetWorkspace.id,
      provenance,
    });
    void run("copy", async () => {
      const saved = await saveConversation(
        server,
        copiedId,
        {
          workspace_id: targetWorkspace.id,
          device_id: targetWorkspace.computerId,
          engine_id: engine,
          title: finalTitle,
          status: "idle",
        },
        0,
      );
      if (clonedTurns.length) {
        await putTurns(
          server,
          copiedId,
          clonedTurns.map((turn) => ({
            id: turn.run.id,
            state: turn.status,
            startedAt: turnStartedAt(turn),
            document: JSON.stringify(compactTurn(turn)),
          })),
        );
      }
      const nextConversation: Conversation = {
        ...blankConversation(
          copiedId,
          targetWorkspace.id,
          targetWorkspace.computerId,
          engine,
          finalTitle,
        ),
        ...(saved ?? {}),
        engine_id: engine,
        turns: clonedTurns,
        queued: [],
        loaded: true,
      };
      useStore.setState((state) => ({
        conversations: [
          nextConversation,
          ...state.conversations.filter((item) => item.id !== copiedId),
        ],
      }));
      onClose();
      onCopied(copiedId);
    });
  };

  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Copy to personal chat"
      footer={
        <View className="gap-2 pt-2">
          {problem ? <Notice tone="error" message={problem} /> : null}
          <Button
            size="lg"
            variant="primary"
            label="Copy"
            busy={Boolean(doing)}
            disabled={!canSubmit}
            onPress={submit}
          />
        </View>
      }
    >
      {offlineMessage ? (
        <View className="gap-3 px-4 py-3">
          <Notice message={offlineMessage} />
        </View>
      ) : (
        <>
          <FormBody>
            <Field
              label="Title"
              value={title}
              maxLength={120}
              returnKeyType="done"
              onChangeText={setTitle}
            />
            <Text size="meta" tone="muted">
              Starts a private personal conversation on your computer seeded with a snapshot of this
              shared chat. Nothing you do there is shared back.
            </Text>
          </FormBody>

          <View accessibilityRole="radiogroup" accessibilityLabel="Folder" className="pb-2">
            <SectionHeading title="Folder on online computer" />
            {onlineWorkspaces.length ? (
              onlineWorkspaces.map((item) => {
                const host = onlineComputerById.get(item.computerId);
                return (
                  <OptionRow
                    key={item.id}
                    label={item.name}
                    detail={host?.name}
                    selected={item.id === targetWorkspace?.id}
                    onPress={() => setPickedWorkspaceId(item.id)}
                  />
                );
              })
            ) : (
              <View className="gap-2 px-4 py-2">
                <Notice message="No personal folder is linked on your online computers yet. Add a folder first to copy this chat." />
                <Button
                  variant="secondary"
                  label="Add folder"
                  onPress={() => {
                    onClose();
                    navigation.navigate("AddWorkspace", { computerId: onlineComputers[0]?.id });
                  }}
                />
              </View>
            )}
          </View>

          {targetWorkspace ? (
            <View accessibilityRole="radiogroup" accessibilityLabel="Agent" className="pb-2">
              <SectionHeading title="Agent" />
              {targetComputer?.online && agents?.problem ? (
                <Notice tone="error" message={agents.problem} className="mx-3 mb-2" />
              ) : null}
              {!engine ? (
                <Notice
                  message={`${targetComputer?.name ?? "That computer"} has no agents yet. Install one on it first.`}
                  className="mx-3 mb-2"
                />
              ) : null}
              {OFFERED_ENGINES.map((id) => (
                <OptionRow
                  key={id}
                  label={ENGINE_NAMES[id]}
                  detail={
                    missing(id)
                      ? `Not installed on ${targetComputer?.name ?? "that computer"}`
                      : undefined
                  }
                  disabled={missing(id)}
                  mark={<AgentLogo agent={id} />}
                  selected={id === engine}
                  onPress={() => setPickedEngine(id)}
                />
              ))}
            </View>
          ) : null}
        </>
      )}
    </BottomSheet>
  );
}
