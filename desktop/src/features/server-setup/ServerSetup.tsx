import { useEffect } from "react";
import { PaneLoading } from "@misty-ui/desktop";
import type { ServerWizardState } from "./serverWizard";
import type { SetupStepProps } from "./setupStepProps";
import { setupSteps, stepAfter, stepBefore } from "./setupSteps";
import { CallsStep } from "./steps/CallsStep";
import { CloudflareStep } from "./steps/CloudflareStep";
import { DomainStep } from "./steps/DomainStep";
import { InstallStep } from "./steps/InstallStep";
import { OwnerStep } from "./steps/OwnerStep";
import { RecoveryStep } from "./steps/RecoveryStep";
import { ServerStep } from "./steps/ServerStep";
import { StartStep } from "./steps/StartStep";
import { useServerWizardStore } from "./useServerWizardStore";
import { useSetup } from "./useSetup";

interface ServerSetupProps {
  /** Back from the first step. */
  onLeave: () => void;
  /** The person owns the server and is signed in to it. */
  onOwned: () => void;
  /** Takes them to Misty's own server instead, where that is a choice. */
  onUseMisty?: () => void;
}

/** The checklist that turns a rented server into a Misty server, one step after another. */
export function ServerSetup(props: ServerSetupProps) {
  const { info, error, load } = useServerWizardStore();
  useEffect(() => void load(), [load]);
  if (!info)
    return (
      <PaneLoading
        label="Loading your setup"
        what="your setup"
        error={error || null}
        onRetry={() => void load()}
      />
    );
  return <Steps {...props} info={info} />;
}

function Steps({
  info,
  onLeave,
  onOwned,
  onUseMisty,
}: ServerSetupProps & { info: ServerWizardState }) {
  const { progress, token, go, finish } = useSetup(info.saved);
  const { step } = progress;
  const before = stepBefore(step);
  const props: SetupStepProps = {
    page: {
      label: "Server setup",
      steps: setupSteps.length,
      current: setupSteps.indexOf(step),
      onBack: () => (before ? go(before) : onLeave()),
      wide: true,
    },
    info,
    progress,
    token,
    finish: (changes) => finish(step, changes),
    skip: () => go(stepAfter(step)),
  };
  switch (step) {
    case "start":
      return <StartStep {...props} onUseMisty={onUseMisty} />;
    case "server":
      return <ServerStep {...props} />;
    case "domain":
      return <DomainStep {...props} />;
    case "cloudflare":
      return <CloudflareStep {...props} />;
    case "install":
      return <InstallStep {...props} />;
    case "calls":
      return <CallsStep {...props} />;
    case "recovery":
      return <RecoveryStep {...props} />;
    case "owner":
      return <OwnerStep {...props} onOwned={onOwned} />;
  }
}
