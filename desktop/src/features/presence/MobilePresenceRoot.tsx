import "./presence_mirror";
import { useEffect } from "react";
import { CallHost } from "@/features/voice";
import { useSignedInAccount } from "@/shared/lib/signed_in_account";
import { useProfileUpdates } from "./profile_updates";
import { useStatusUpdates } from "./status_store";

export function MobilePresenceRoot({ accountId }: { accountId: string | undefined }) {
  useEffect(() => {
    useSignedInAccount.setState({ userId: accountId });
  }, [accountId]);
  useStatusUpdates(accountId);
  useProfileUpdates(accountId);
  return accountId ? <CallHost /> : null;
}
