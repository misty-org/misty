import { DesktopSettingsRow as Row } from "@/features/settings";
import { ChoiceControl } from "@/features/settings/SettingsControls";
import { useAgentPace, type AgentPaceMode } from "@/features/agents/spaces-gateway/spaces_gateway";
import { KeepAwakeSection } from "./KeepAwakeSection";

const paceChoices = [
  { value: "human", label: "Natural" },
  { value: "fast", label: "Fast forward" },
];

export function AgentBehaviorSection() {
  const mode = useAgentPace((state) => state.mode);
  const setMode = useAgentPace((state) => state.setMode);

  return (
    <>
      <Row
        label="Agent pace in documents"
        description="Watch agents write at a natural reading pace, or apply edits right away."
      >
        <ChoiceControl
          value={mode}
          options={paceChoices}
          disabled={false}
          onValueChange={(next) => setMode(next as AgentPaceMode)}
        />
      </Row>
      <KeepAwakeSection />
    </>
  );
}
