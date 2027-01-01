import { useEffect } from "react";
import { Button, PropertyList, StepPage } from "@misty-ui/desktop";
import { ActionProgress } from "@features/account/server-setup/ActionProgress";
import { serverWizard } from "@features/account/server-setup/serverWizard";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";
import { useServerActionStore } from "@features/account/server-setup/useServerActionStore";

export function InstallStep({ page, progress, token, finish }: SetupStepProps) {
  const { address, hostname } = progress;
  const start = useServerActionStore((state) => state.start);
  const last = useServerActionStore((state) => state.runs[address]);
  const run = last?.action === "install" ? last : undefined;
  const installed = progress.done.includes("install");

  // It may have finished while another page was open.
  const version = run?.done?.ok ? run.done.version : undefined;
  useEffect(() => {
    if (version !== undefined && !installed) finish({ version });
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when the install ends
  }, [version, installed]);

  const install = async () => {
    const done = await start(address, "install", () =>
      serverWizard.install({ address, hostname, token: token.read() }),
    );
    if (done?.ok) token.forget();
  };

  return (
    <StepPage
      {...page}
      title="Install Misty"
      line="Misty installs Docker if it’s missing, writes the settings and starts everything. It takes a few minutes, so keep Misty open."
      actions={
        <>
          {installed ? (
            <Button size="lg" disabled={run?.running} onClick={() => void install()}>
              Install again
            </Button>
          ) : null}
          {installed ? (
            <Button variant="primary" size="lg" disabled={run?.running} onClick={() => finish()}>
              Continue
            </Button>
          ) : (
            <Button
              variant="primary"
              size="lg"
              disabled={Boolean(run?.running) || Boolean(version)}
              onClick={() => void install()}
            >
              {run && !run.running ? "Try again" : "Install"}
            </Button>
          )}
        </>
      }
    >
      <PropertyList
        layout="grouped"
        label="What gets installed"
        items={[
          { label: "Server", value: address },
          { label: "Address", value: hostname },
        ]}
      />
      {run ? <ActionProgress run={run} /> : null}
    </StepPage>
  );
}
