import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Button, notify, StepPage } from "@misty-ui/desktop";
import {
  checkServerCanChange,
  chooseServer,
  isMistyCloud,
  useServerChoice,
} from "@api/deployment/serverChoice";
import { parseServerAddress, serverHost, useAuth } from "@features/account";
import { OwnerAccount } from "@features/account/server-setup/OwnerAccount";
import { Problems } from "@features/account/server-setup/Problems";
import type { SetupStepProps } from "@features/account/server-setup/setupStepProps";
import { errorText } from "@shared/lib/format";
import { routes } from "@app/shell/routes";

/** The last step: an account of their own on the new server. */
export function OwnerStep({
  page,
  progress,
  finish,
  onOwned,
}: SetupStepProps & { onOwned: () => void }) {
  const { user, logout } = useAuth();
  const navigate = useNavigate();
  const choice = useServerChoice((state) => state.choice);
  const [busy, setBusy] = useState(false);
  const parsed = parseServerAddress(progress.hostname);
  if ("error" in parsed)
    return (
      <StepPage {...page} title="You’re the owner">
        <Problems error={parsed.error} />
      </StepPage>
    );
  const { apiBase } = parsed;
  const here = choice?.mode === "server" ? choice.url : "";

  if (user && here !== apiBase) {
    const signOut = async () => {
      setBusy(true);
      try {
        await checkServerCanChange(apiBase);
        await logout();
        await chooseServer(apiBase);
        // Signing out goes to the sign-in page; the setup opens again at this step.
        navigate(routes.serverSetup, { replace: true, state: { setup: true } });
      } catch (failure) {
        // Signing out may have closed this page already.
        notify({ message: errorText(failure), tone: "error" });
        setBusy(false);
      }
    };
    return (
      <StepPage
        {...page}
        title="Your server is ready"
        line={`This computer is signed in to ${isMistyCloud(choice) ? "Misty’s server" : serverHost(here)} as ${user.email || user.username}. It uses one server at a time, so sign out there to make your account on ${progress.hostname}.`}
        actions={
          <Button variant="primary" size="lg" disabled={busy} onClick={() => void signOut()}>
            Sign out
          </Button>
        }
      />
    );
  }

  return (
    <StepPage
      {...page}
      title="You’re the owner"
      line={`Make your account on ${progress.hostname}. The code proves the server is yours.`}
    >
      <OwnerAccount
        apiBase={apiBase}
        address={progress.address}
        onOwned={() => {
          finish();
          onOwned();
        }}
      />
    </StepPage>
  );
}
