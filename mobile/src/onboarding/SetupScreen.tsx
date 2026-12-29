import { useState } from "react";
import { useAccount } from "@/model/account_store";
import { ComputerStep } from "./ComputerStep";
import { NotificationsStep } from "./NotificationsStep";
import { SpaceStep } from "./SpaceStep";

export type StepProps = { steps: number; current: number; onDone: () => void };

/** What a new account still needs, one step at a time. The app opens once none is left. */
export function SetupScreen() {
  const { setup, setupDone } = useAccount();
  const [steps] = useState(setup);
  const step = setup[0];
  if (!step) return null;
  const props: StepProps = { steps: steps.length, current: steps.indexOf(step), onDone: () => setupDone(step) };
  if (step === "space") return <SpaceStep {...props} onSkip={props.onDone} />;
  if (step === "computer") return <ComputerStep {...props} />;
  return <NotificationsStep {...props} />;
}
