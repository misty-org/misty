import {
  Button,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  StateMark,
  StepPage,
  type StateMarkKind,
} from "@misty-ui/desktop";
import { Problems } from "@features/account/server-setup/Problems";
import type { CheckFacts } from "@features/account/server-setup/serverWizard";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";
import { useServerCheck } from "@features/account/server-setup/useServerCheck";

type PortState = CheckFacts["calls"]["ports"][number]["state"];

const marks: Record<PortState, { kind: StateMarkKind; label: string }> = {
  open: { kind: "done", label: "Open" },
  closed: { kind: "failed", label: "Closed" },
  unknown: { kind: "waiting", label: "Misty can’t tell from here" },
};

/** Calls reach the server directly, so its provider's firewall has to let them in. */
export function CallsStep({ page, info, progress, finish, skip }: SetupStepProps) {
  const { check, error, busy, run } = useServerCheck("calls");
  const found = check?.facts.ports ?? [];
  const submit = async () => {
    const answer = await run({ address: progress.address });
    if (answer?.ok && !answer.facts.ports.some(({ state }) => state === "unknown")) finish();
  };
  return (
    <StepPage
      {...page}
      title="Open the ports for calls"
      line="Voice and video reach your server directly. Open these ports to everyone in your provider’s firewall, not on the server itself."
      actions={
        <>
          <Button size="lg" disabled={busy} onClick={() => (check?.ok ? finish() : skip())}>
            {check?.ok ? "Continue" : "Skip"}
          </Button>
          <Button variant="primary" size="lg" disabled={busy} onClick={() => void submit()}>
            {check || error ? "Check again" : "Check"}
          </Button>
        </>
      }
      foot="Everything except calls works without them. Hub shows later whether they work."
    >
      <SettingsSection>
        {info.ports.map(({ port, protocol, why }) => {
          const state = found.find(
            (item) => item.port === port && item.protocol === protocol,
          )?.state;
          return (
            <SettingsRow
              key={`${protocol}:${port}`}
              compact
              label={`${protocol.toUpperCase()} ${port}`}
              description={why}
            >
              {state ? <StateMark {...marks[state]} /> : null}
            </SettingsRow>
          );
        })}
      </SettingsSection>
      {busy ? <PaneLoading row label="Checking the ports" /> : null}
      <Problems problems={check?.problems} error={error} />
    </StepPage>
  );
}
