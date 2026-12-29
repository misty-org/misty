import type { StepPageProps } from "@misty/ui";
import type { HeldToken } from "./held_token";
import type { ServerWizardState } from "./server_wizard";
import type { finishStep, SetupProgress } from "./setup_steps";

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
