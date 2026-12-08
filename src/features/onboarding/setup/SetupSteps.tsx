import { RecoveryKeyStep, useRecoveryStepDone, type SetupStep } from "@/features/account";

export const setupStepCopy: Record<SetupStep, string> = {
  recovery: "Save your recovery key",
};

export function useSetupSteps(): SetupStep[] {
  return ["recovery"];
}

export function useSetupStepDone(step: SetupStep | null): boolean {
  const recovery = useRecoveryStepDone();
  return step === "recovery" ? recovery : true;
}

export function SetupStepBody(_props: { step: SetupStep; onNext(): void }) {
  return <RecoveryKeyStep />;
}
