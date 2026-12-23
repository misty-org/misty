import { currentAPIBase, isMistyCloud, useServerChoice } from "@/api/deployment/server_choice";
import { useAuth } from "@/features/account/sessions/auth_state";
import { serverHost } from "@/features/account/setup/server_setup";
import { DesktopSettingsRow as Row } from "@/features/settings";

export function ServerSection() {
  const { user } = useAuth();
  const choice = useServerChoice((state) => state.choice);
  const base = currentAPIBase();
  const host = isMistyCloud(choice) ? "Misty Cloud" : base ? serverHost(base) : "";
  return (
    <Row
      label="Misty server"
      description={
        user ? `${host}. Signed in as ${user.email || user.username}.` : `${host}. Not signed in.`
      }
    >
      {null}
    </Row>
  );
}
