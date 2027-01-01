import { useEffect, useState } from "react";
import { Button, CodeBlock, PaneLoading, StepPage, Text } from "@misty-ui/desktop";
import { Problems } from "@features/account/server-setup/Problems";
import { ServerAddressField } from "@features/account/server-setup/ServerAddressField";
import { serverWizard } from "@features/account/server-setup/serverWizard";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";
import { useServerAddress } from "@features/account/server-setup/useServerAddress";
import { errorText } from "@shared/lib/format";

/** The key a provider asks for, so this computer can sign in to the new server. */
function SshKey() {
  const [key, setKey] = useState<string | null>();
  const [error, setError] = useState("");
  const read = (create: boolean) => {
    setError("");
    return serverWizard.sshKey(create).then(
      ({ publicKey }) => setKey(publicKey),
      (failure: unknown) => {
        setKey(null);
        setError(errorText(failure));
      },
    );
  };
  useEffect(() => void read(false), []);
  return (
    <div className="grid gap-2">
      <Text size="control" weight="medium">
        Your SSH key
      </Text>
      <Text size="meta" tone="muted" wrap>
        Add it where the provider asks for an SSH key, so this computer can reach the server.
      </Text>
      {key === undefined ? (
        <PaneLoading row label="Looking for your SSH key" />
      ) : key ? (
        <CodeBlock wrap code={key} copyLabel="Copy SSH key" />
      ) : (
        <div>
          <Button onClick={() => void read(true)}>Make a key</Button>
        </div>
      )}
      <Problems error={error} />
    </div>
  );
}

export function ServerStep({ page, progress, finish }: SetupStepProps) {
  const server = useServerAddress(progress.address, (address) => finish({ address }));
  return (
    <StepPage
      {...page}
      title="Rent a server"
      line="Any company that rents Linux servers works. Choose Ubuntu or Debian, and keep disk encryption on."
      actions={
        <Button
          variant="primary"
          size="lg"
          disabled={server.busy || !server.address.trim()}
          onClick={() => void server.submit()}
        >
          Check
        </Button>
      }
    >
      <SshKey />
      <ServerAddressField server={server} />
      {server.busy ? <PaneLoading row label="Checking the server" /> : null}
    </StepPage>
  );
}
