import { engineName } from "@misty/agent-kit/engines/engineNames";
import {
  joiningSteps,
  memberOf,
  writeStep,
  type SharedWorkspace,
} from "@misty/live/spaces/sharedWorkspaces";
import {
  ActionSheet,
  GroupRow,
  Icon,
  Notice,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { Check, Circle, Monitor } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { useShared } from "@/state/sharedStore";
import { useStore } from "@/state/store";

/** What is left before this person can send a message here. A phone runs nothing, so past picking a computer it is done there. */
export function Joining({ workspace }: { workspace: SharedWorkspace }) {
  const computers = useStore((state) => state.computers);
  const [picking, setPicking] = useState(false);
  const { doing, problem, run } = useDoing();
  const mine = memberOf(workspace, me);
  const steps = joiningSteps(workspace, me);
  const name = mine?.device_name || "your computer";
  const pick = (id: string) =>
    id !== mine?.device_id &&
    void run("pick", () => useShared.getState().pickComputer(workspace, id));
  const step = (done: boolean, label: string, line: string) => (
    <GroupRow
      face={<Mark done={done} />}
      label={label}
      line={line}
      spoken={done ? "Done" : "Still to do"}
    />
  );
  return (
    <View className="gap-2">
      <SectionHeading title="Join this workspace" />
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      <RowGroup
        note={
          steps.ready
            ? "You can send messages here now."
            : "You can send messages once these are done. Until then you can read along."
        }
      >
        <GroupRow
          face={<Mark done={steps.computer} />}
          label="Pick your computer"
          line="Your messages run on it, with your own agent. Nobody else can run anything there."
          value={mine?.device_name || undefined}
          spoken={steps.computer ? "Done" : "Still to do"}
          busy={doing === "pick"}
          disabled={!computers.length}
          onPress={() => setPicking(true)}
        />
        {step(
          steps.project,
          "Get the project",
          steps.project ? `It is on ${name}.` : `Open Misty on ${name} to do this there.`,
        )}
        {workspace.setup.length > 0 || !steps.setup
          ? step(
              steps.setup,
              workspace.setup.length > 0 ? "Run the setup steps" : "Review setup and project files",
              steps.setup
                ? `They ran on ${name}.`
                : workspace.setup.length > 0
                  ? `Look at them and run them on ${name}: ${workspace.setup.map(writeStep).join(", ")}`
                  : `Open Misty on ${name} to review setup and any agent config files before joining.`,
            )
          : null}
        {step(
          steps.agent,
          `Set up ${engineName(workspace.engine_id)}`,
          steps.agent
            ? `You are signed in on ${name}.`
            : `Install it on ${name} and sign in as yourself.`,
        )}
      </RowGroup>
      {computers.length ? null : (
        <Text size="meta" tone="muted" className="px-6">
          You have no computer in Misty yet. Install Misty on one and sign in.
        </Text>
      )}
      <ActionSheet
        open={picking}
        onClose={() => setPicking(false)}
        title="Your computer"
        rows={computers.map((computer) => ({
          label: computer.name,
          icon: Monitor,
          detail: computer.online ? undefined : "Offline",
          selected: computer.id === mine?.device_id,
          onPress: () => pick(computer.id),
        }))}
      />
    </View>
  );
}

const Mark = ({ done }: { done: boolean }) => (
  <Icon icon={done ? Check : Circle} color={done ? "state-done" : "cream-muted"} />
);
