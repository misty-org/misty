import { InlineLink } from "@misty-ui/desktop";
import { useNavigate } from "react-router-dom";
import { isMistyCloud, useServerChoice } from "@api/deployment/serverChoice";
import { useAuth } from "@features/account/AuthContext";
import { serverHost } from "@features/account/setup/serverAddress";
import { routes } from "@app/shell/routes";

/** Which server the account is on, when it isn't Misty's own. */
export default function ServerLine() {
  const choice = useServerChoice((state) => state.choice);
  const { user } = useAuth();
  const navigate = useNavigate();
  if (choice?.mode !== "server" || isMistyCloud(choice)) return null;
  return (
    <span className="mt-2 block">
      {`On ${serverHost(choice.url)}. `}
      {user ? null : (
        <InlineLink onClick={() => navigate(routes.serverSetup)}>Change server</InlineLink>
      )}
    </span>
  );
}
