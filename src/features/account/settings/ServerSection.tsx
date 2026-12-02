import { currentAPIBase, useServerChoice } from "@/api/deployment/server_choice";
import { useAuth } from "@/features/account/sessions/auth_state";
import { openSignInSheet, serverHost } from "@/features/account/setup/server_setup";
import { Button } from "@misty/ui";
import { DesktopSettingsRow as Row } from "@/features/settings";

export function ServerSection() {
  const { user } = useAuth();
  const choice = useServerChoice((state) => state.choice);
  const base = choice ? (choice.mode === "server" ? choice.url : "") : currentAPIBase();
  const host = base ? serverHost(base) : "";
  return (
    <Row
      label="Misty server"
      description={
        host
          ? user
            ? `${host}. Signed in as ${user.email || user.username}.`
            : `${host}. Not signed in.`
          : "None chosen yet."
      }
    >
      <Button variant="secondary" onClick={() => openSignInSheet("setup")}>
        {host ? "Change" : "Set up"}
      </Button>
    </Row>
  );
}
