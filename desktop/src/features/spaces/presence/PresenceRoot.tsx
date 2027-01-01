import "./presenceMirror";
import { useEffect } from "react";
import { TaskNotifier, connectStatusControl } from "@features/spaces";
import { CallHost } from "@features/spaces/voice";
import { MessageNotifier } from "./MessageNotifier";
import { useProfileUpdates } from "./profileUpdates";
import { useSignedInAccount } from "@shared/lib/signedInAccount";
import { setStatusFromApp, useStatusUpdates } from "./statusStore";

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
