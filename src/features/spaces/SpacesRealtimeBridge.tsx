import { useAuth } from "@/features/account";
import { useEffect } from "react";
import { SpaceAgentsBroadcast } from "./list/SpaceAgentsBroadcast";
import { registerSpaceClaimsTool } from "./list/space_claims_tool";
import { SpacesRealtimeConnection } from "./SpacesRealtimeConnection";

export function SpacesRealtimeBridge() {
  const { user, transitioning } = useAuth();
  const accountId = user?.id ?? "";
  useEffect(registerSpaceClaimsTool, []);
  return (
    <>
      <SpacesRealtimeConnection />
      {accountId && !transitioning ? <SpaceAgentsBroadcast /> : null}
    </>
  );
}
