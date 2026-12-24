import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@misty/work/engines/engine_names";
import { BottomSheet, Mark, Notice, OptionRow, SectionHeading } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { AgentsInWorkspace } from "@/editor/documents";
import { useAgents } from "@/model/agent_store";
import { useStore } from "@/model/store";
import type { PagesNavigation } from "@/shell/pages";
import { WorkspaceOptions } from "@/workspaces/WorkspaceOptions";
import { WorkComposer } from "./composer/WorkComposer";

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
  const { workspaces, computers, start } = useStore();
  const navigation = useNavigation<PagesNavigation>();
  const [pickedWorkspace, setPickedWorkspace] = useState(preset);
  const [picked, setPicked] = useState<EngineId>("claude");
  const workspace = workspaces.find((item) => item.id === pickedWorkspace) ?? workspaces[0];
  const computer = computers.find((item) => item.id === workspace?.computerId);
  const agents = useAgents((state) => state.agents[computer?.id ?? ""]);
  const missing = (id: EngineId) => agents?.value?.find((agent) => agent.id === id)?.installed === false;
  const engine = missing(picked) ? OFFERED_ENGINES.find((id) => !missing(id)) : picked;
  const draft = given === undefined ? "new" : "new/task";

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
            <WorkComposer
              autoFocus
              draft={draft}
              computer={computer}
              engine={engine}
              workspaceId={workspace.id}
              prompt="What should it do?"
              sendLabel="Start"
              onSend={async (message) => {
                const id = start({ message, workspaceId: workspace.id, engine, threadId: workspace.id === preset ? threadId : undefined });
                onClose();
                onStarted(id);
                return id;
              }}
            />
          </View>
        ) : null
      }
    >
      {/* Listened to before the first message, so no edit of the agent's is missed. */}
      {open && workspace ? <AgentsInWorkspace id={workspace.id} /> : null}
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
        {computer?.online && agents?.problem ? <Notice tone="error" message={agents.problem} className="mx-3 mb-2" /> : null}
        {workspace && !engine ? <Notice message={`${computer?.name ?? "That computer"} has no agents yet. Install one on it first.`} className="mx-3 mb-2" /> : null}
        {OFFERED_ENGINES.map((id) => (
          <OptionRow
            key={id}
            label={ENGINE_NAMES[id]}
            detail={missing(id) ? `Not installed on ${computer?.name ?? "that computer"}` : undefined}
            disabled={missing(id)}
            mark={<Mark of={`engine:${id}`} />}
            selected={id === engine}
            onPress={() => setPicked(id)}
          />
        ))}
      </View>
    </BottomSheet>
  );
}
