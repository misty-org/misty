import type { ServerWizardProgress, ServerWizardStep } from "./server_wizard";

/** The checklist, in the order it is done. */
export const setupSteps: readonly ServerWizardStep[] = [
  "start",
  "server",
  "domain",
  "cloudflare",
  "install",
  "calls",
  "recovery",
  "owner",
];

export type SetupProgress = Omit<ServerWizardProgress, "updatedAt">;

export const blankSetup = (): SetupProgress => ({
  address: "",
  hostname: "",
  ownerEmail: "",
  step: "start",
  done: [],
  version: "",
});

/** The setup somebody started and left, newest first. */
export const unfinishedSetup = <P extends SetupProgress>(saved: readonly P[]): P | undefined =>
  saved.find((progress) => !progress.done.includes("owner"));

/** The server at this address on the web, when this computer has set it up or reached it over SSH. */
export const reachableServer = <P extends SetupProgress>(
  saved: readonly P[],
  hostname: string,
): P | undefined =>
  saved.find(
    (progress) =>
      Boolean(progress.address) &&
      progress.hostname === hostname &&
      progress.done.includes("install"),
  );

/** Misty never keeps the Cloudflare token, so a setup left at Install goes back a step to ask for it. */
export const resumeSetup = (progress: SetupProgress): SetupProgress =>
  progress.step === "install" && !progress.done.includes("install")
    ? { ...progress, step: "cloudflare" }
    : progress;

export function stepAfter(step: ServerWizardStep): ServerWizardStep {
  return setupSteps[setupSteps.indexOf(step) + 1] ?? step;
}

export function stepBefore(step: ServerWizardStep): ServerWizardStep | undefined {
  return setupSteps[setupSteps.indexOf(step) - 1];
}

/**
 * Checks a step off and moves to the next. Another server or another address means what was done
 * after that step was for something else, so those steps open again.
 */
export function finishStep(
  progress: SetupProgress,
  step: ServerWizardStep,
  changes: Partial<Pick<SetupProgress, "address" | "hostname" | "version">> = {},
): SetupProgress {
  const moved =
    (changes.address !== undefined && changes.address !== progress.address) ||
    (changes.hostname !== undefined && changes.hostname !== progress.hostname);
  const at = setupSteps.indexOf(step);
  // A domain stays checked when only the server changed.
  const stays = (id: ServerWizardStep) =>
    !moved || setupSteps.indexOf(id) < at || (step === "server" && id === "domain");
  const done = setupSteps.filter((id) => id === step || (progress.done.includes(id) && stays(id)));
  return { ...progress, ...changes, done, step: stepAfter(step) };
}

export const setupName = (progress: SetupProgress) =>
  progress.hostname || progress.address || "your server";

export const setupPlace = (progress: SetupProgress) =>
  `Step ${setupSteps.indexOf(progress.step) + 1} of ${setupSteps.length}`;
