import "./presence_mirror";
import { useEffect } from "react";
import { TaskNotifier, connectStatusControl } from "@/features/spaces";
import { CallHost } from "@/features/voice";
import { MessageNotifier } from "./MessageNotifier";
import { useProfileUpdates } from "./profile_updates";
import { useSignedInAccount } from "@/shared/lib/signed_in_account";
import { setStatusFromApp, useStatusUpdates } from "./status_store";

export function PresenceRoot({ accountId }: { accountId: string | undefined }) {
  useEffect(() => {
    useSignedInAccount.setState({ userId: accountId });
  }, [accountId]);
  useEffect(() => connectStatusControl(setStatusFromApp), []);
  useStatusUpdates(accountId);
  useProfileUpdates(accountId);
  return accountId ? (
    <>
      <CallHost />
      <MessageNotifier accountId={accountId} />
      <TaskNotifier accountId={accountId} />
    </>
  ) : null;
}
