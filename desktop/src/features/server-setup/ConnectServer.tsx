import { useState } from "react";
import { Button, FieldError, SettingsRow } from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import { ServerAddressField } from "./ServerAddressField";
import { blankSetup, setupSteps } from "./setupSteps";
import { useServerAddress } from "./useServerAddress";
import { useServerWizardStore } from "./useServerWizardStore";

/** For a server that was set up from another computer: its SSH address, so this one can look after it too. */
export function ConnectServer({ hostname }: { hostname: string }) {
  const [open, setOpen] = useState(false);
  const [error, setError] = useState("");
  const save = useServerWizardStore((state) => state.save);
  const server = useServerAddress("", (address, facts) => {
    if (!facts.installed) {
      setError("Misty isn’t installed on that server. Check that it’s the right one.");
      return;
    }
    const progress = { ...blankSetup(), address, hostname, step: "owner" as const };
    save({ ...progress, done: [...setupSteps] }).catch((failure: unknown) =>
      setError(errorText(failure)),
    );
  });
  return (
    <>
      <SettingsRow
        label="Look after it from here"
        description="With its SSH address, this computer can update the server and back it up."
      >
        {open ? null : (
          <Button variant="secondary" onClick={() => setOpen(true)}>
            Connect
          </Button>
        )}
      </SettingsRow>
      {open ? (
        <div className="grid gap-3 px-3 pb-3">
          <ServerAddressField
            server={{
              ...server,
              change: (address) => {
                setError("");
                server.change(address);
              },
            }}
          />
          <FieldError message={error} />
          <div>
            <Button
              variant="primary"
              disabled={server.busy || !server.address.trim()}
              onClick={() => void server.submit()}
            >
              Connect
            </Button>
          </div>
        </div>
      ) : null}
    </>
  );
}
