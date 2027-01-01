import { useState } from "react";
import { Button, Checkbox, CodeBlock, Field, StepPage, Text } from "@misty-ui/desktop";
import { Problems } from "@features/account/server-setup/Problems";
import { serverWizard } from "@features/account/server-setup/serverWizard";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";
import { errorText } from "@shared/lib/format";

/** The secret is read from the server only when asked for, and gone when the page closes. */
export function RecoveryStep({ page, progress, finish }: SetupStepProps) {
  const { address } = progress;
  const alreadyDone = progress.done.includes("recovery");
  const [secret, setSecret] = useState("");
  const [savedFile, setSavedFile] = useState(alreadyDone);
  const [saved, setSaved] = useState(alreadyDone);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const revealed = Boolean(secret) || savedFile;
  const work = async (job: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await job();
    } catch (failure) {
      setError(errorText(failure));
    } finally {
      setBusy(false);
    }
  };
  const saveFile = () =>
    work(async () => {
      if ((await serverWizard.saveRecovery(address)).path) {
        setSavedFile(true);
        setSaved(true);
      }
    });
  const show = () =>
    work(async () => {
      setSecret((await serverWizard.recovery(address)).secret);
    });
  return (
    <StepPage
      {...page}
      title="Save the recovery secret"
      line="If the server is ever lost, only this can read its backups and two-factor sign-ins again. Nobody can make you another one, not even Misty."
      actions={
        <Button
          variant="primary"
          size="lg"
          disabled={!revealed || !saved || busy}
          onClick={() => finish()}
        >
          Continue
        </Button>
      }
    >
      <div className="flex gap-2">
        <Button disabled={busy} onClick={() => void saveFile()}>
          Save to a file
        </Button>
        {secret ? null : (
          <Button variant="quiet" disabled={busy} onClick={() => void show()}>
            Show it
          </Button>
        )}
      </div>
      {secret ? <CodeBlock wrap code={secret} copyLabel="Copy recovery secret" /> : null}
      <Text size="meta" tone="muted" wrap>
        Keep it in a password manager or on another computer, never on the server.
      </Text>
      <Field layout="inline" label="I saved it somewhere safe">
        <Checkbox
          checked={saved}
          disabled={!revealed || busy}
          onCheckedChange={(on) => setSaved(on === true)}
        />
      </Field>
      <Problems error={error} />
    </StepPage>
  );
}
