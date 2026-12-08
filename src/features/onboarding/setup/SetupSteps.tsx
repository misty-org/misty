import {
  normalizeDockingLayout,
  rememberDockingLayout,
  type TabSide,
} from "@/app/shell/docking_layout";
import { useWindowDockingLayout, useWorkspaceStore } from "@/features/app-windows";
import { PreviewChoice } from "./PreviewChoice";
import { TabsPreview } from "./SetupPreviews";

import { RecoveryKeyStep, useRecoveryStepDone, type SetupStep } from "@/features/account";

export const setupStepCopy: Record<SetupStep, string> = {
  tabs: "Where do you want the sidebar?",
  recovery: "Save your recovery key",
};

export function useSetupSteps(): SetupStep[] {
  return ["tabs", "recovery"];
}

export function useSetupStepDone(step: SetupStep | null): boolean {
  const recovery = useRecoveryStepDone();
  return step === "recovery" ? recovery : true;
}

export function SetupStepBody(props: { step: SetupStep; onNext(): void }) {
  if (props.step === "recovery") return <RecoveryKeyStep />;
  return <TabsStep />;
}

const tabSideChoices: Array<{ value: TabSide; label: string }> = [
  { value: "left", label: "Left" },
  { value: "right", label: "Right" },
];

function TabsStep() {
  const layout = useWindowDockingLayout();
  const setLayout = useWorkspaceStore((state) => state.setWindowDockingLayout);
  return (
    <div className="flex flex-col gap-3">
      <div role="radiogroup" aria-label="Sidebar side" className="grid grid-cols-2 gap-3">
        {tabSideChoices.map((choice) => (
          <PreviewChoice
            key={choice.value}
            label={choice.label}
            selected={layout.tabs === choice.value}
            onSelect={() => {
              const next = normalizeDockingLayout({
                navigation: layout.navigation,
                tabs: choice.value,
              });
              setLayout(next);
              rememberDockingLayout(next);
            }}
          >
            <TabsPreview side={choice.value} />
          </PreviewChoice>
        ))}
      </div>
    </div>
  );
}
