import { useEffect } from "react";
import { useStatusUpdates } from "./status_store";
import { useProfileUpdates } from "./direct_data";
import { useDirectAccount } from "./direct_account";
import { CallHost } from "./calls/CallHost";
import { MessageNotifier } from "./MessageNotifier";
import { TaskNotifier } from "@/features/spaces";

export function DirectRoot({ accountId }: { accountId: string | undefined }) {
  useEffect(() => {
    useDirectAccount.setState({ userId: accountId });
  }, [accountId]);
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
