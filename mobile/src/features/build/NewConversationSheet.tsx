import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@misty/agent-kit/engines/engineNames";
import type { WorktreeSetup } from "@misty/core/workspaces/workspaceRequests";
import {
  AgentLogo,
  BottomSheet,
  ConfirmSheet,
  Notice,
  OptionRow,
  SectionHeading,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { useAgents } from "@/state/agentStore";
import { useDoing } from "@/state/asked";
import { useStore } from "@/state/store";
import { useWorkspaces } from "@/state/workspaceStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { WorkspaceOptions } from "@/features/build/workspaces/WorkspaceOptions";
import { WorkComposer } from "./composer/WorkComposer";
import { PlaceOptions, useStartPlace, type PickedPlace } from "./PlaceOptions";
import { startInPlace } from "./startPlace";

export function NewConversationSheet({
  open,
  prompt: given,
  workspaceId: preset,
  threadId,
  onClose,
  onStarted,
}: {
  open: boolean;
  /** What it opens with, such as a task to work on. Otherwise it keeps what was typed last. */
  prompt?: string;
  /** The workspace it starts with. */
  workspaceId?: string;
  /** The thread of that workspace it belongs to. */
  threadId?: string;
  onClose: () => void;
  onStarted: (id: string) => void;
}) {
  const computers = useStore((state) => state.computers);
  const workspaces = useWorkspaces();
  const navigation = useNavigation<PagesNavigation>();
  const [pickedWorkspace, setPickedWorkspace] = useState(preset);
  const [picked, setPicked] = useState<EngineId>("claude");
  const workspace = workspaces.find((item) => item.id === pickedWorkspace) ?? workspaces[0];
  const computer = computers.find((item) => item.id === workspace?.computerId);
  const agents = useAgents((state) => state.agents[computer?.id ?? ""]);
  const missing = (id: EngineId) =>
    agents?.value?.find((agent) => agent.id === id)?.installed === false;
  const engine = missing(picked) ? OFFERED_ENGINES.find((id) => !missing(id)) : picked;
  const draft = given === undefined ? "new" : "new/task";
  // A branch belongs to one repository, so nothing picked for one workspace counts in another.
  const [placed, setPlaced] = useState<{ workspaceId?: string; picked: PickedPlace }>({
    picked: {},
  });
  const place = placed.workspaceId === workspace?.id ? placed.picked : {};
  const at = useStartPlace(open, workspace, computer, place);
  const { doing, problem, setProblem, run } = useDoing();
  const [setup, setSetup] = useState<WorktreeSetup>();
  const decided = useRef<(runs: boolean) => void>(undefined);
  const decide = (runs: boolean) => {
    setSetup(undefined);
    decided.current?.(runs);
    decided.current = undefined;
  };

  useEffect(() => {
    if (open && given !== undefined) useAgents.getState().write("new/task", given);
  }, [given, open]);
  useEffect(() => {
    if (open && computer?.online) void useAgents.getState().loadAgents(computer.id);
  }, [computer?.id, computer?.online, open]);

  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="New conversation"
      footer={
        engine && workspace ? (
          <View className="pt-2">
            {problem ? (
              <Notice
                tone="error"
                message={problem}
                action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
                className="mx-3 mb-2"
              />
            ) : null}
            {doing ? (
              <View className="flex-row items-center gap-2 px-5 pb-2">
                <Spinner />
                <Text
                  size="meta"
                  tone="muted"
                >{`Getting its place ready on ${computer?.name ?? "its computer"}`}</Text>
              </View>
            ) : null}
            <WorkComposer
              autoFocus
              draft={draft}
              computer={computer}
              engine={engine}
              workspaceId={workspace.id}
              prompt="What should it do?"
              sendLabel="Start"
              onSend={async (message) => {
                if (doing) return undefined;
                if (at.wrong) {
                  setProblem(at.wrong);
                  return undefined;
                }
                const started: { id?: string } = {};
                await run("start", async () => {
                  started.id = await startInPlace({
                    message,
                    workspace,
                    computer,
                    engine,
                    threadId: workspace.id === preset ? threadId : undefined,
                    at: at.at,
                    askSetup: (asked) =>
                      new Promise((resolve) => {
                        decided.current = resolve;
                        setSetup(asked);
                      }),
                  });
                });
                if (!started.id) return undefined;
                setPlaced({ picked: {} });
                onClose();
                onStarted(started.id);
                return started.id;
              }}
            />
          </View>
        ) : null
      }
    >
      <WorkspaceOptions
        picked={workspace?.id}
        onPick={setPickedWorkspace}
        asleep={(name) => `Waits for ${name}`}
        onAdd={() => {
          onClose();
          navigation.navigate("AddWorkspace");
        }}
      />
      {workspace ? (
        <PlaceOptions
          workspace={workspace}
          picked={place}
          onPick={(picked) => setPlaced({ workspaceId: workspace.id, picked })}
          start={at}
        />
      ) : null}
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
            onPress={() => setPicked(id)}
          />
        ))}
      </View>
      <ConfirmSheet
        open={Boolean(setup)}
        // Run or not, the worktree is there and the conversation starts in it.
        onClose={() => decide(false)}
        title="Run its setup?"
        body={`The worktree is ready. ${setup?.file ?? ""} asks to run this in it on ${computer?.name ?? "its computer"}. Misty runs it in later worktrees too, until it changes.`}
        confirm="Run setup"
        cancel="Skip"
        onConfirm={() => decide(true)}
      >
        <Text mono selectable size="meta" className="rounded-lg bg-row-hover px-3 py-2.5">
          {setup?.command}
        </Text>
      </ConfirmSheet>
    </BottomSheet>
  );
}
