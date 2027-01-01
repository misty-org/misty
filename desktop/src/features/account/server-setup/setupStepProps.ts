import type { StepPageProps } from "@misty-ui/desktop";
import type { HeldToken } from "./heldToken";
import type { ServerWizardState } from "./serverWizard";
import type { finishStep, SetupProgress } from "./setupSteps";

export interface SetupStepProps {
  /** The step's place in the checklist, and the way back. */
  page: Pick<StepPageProps, "label" | "steps" | "current" | "onBack" | "wide">;
  info: ServerWizardState;
  progress: SetupProgress;
  token: HeldToken;
  /** Checks the step off and opens the next one. */
  finish: (changes?: Parameters<typeof finishStep>[2]) => void;
  /** Opens the next one and leaves this step unchecked. */
  skip: () => void;
}
