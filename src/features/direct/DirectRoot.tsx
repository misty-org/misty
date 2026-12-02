import { useEffect } from "react";
import { notify } from "@misty/ui";
import { directAPI } from "./api";
import { useStatusUpdates } from "./status_store";
import { useProfileUpdates } from "./direct_data";
import { useDirectAccount } from "./direct_account";
import { IncomingCallHost } from "./calls/IncomingCallHost";
import { MessageNotifier } from "./MessageNotifier";
import { TaskNotifier } from "@/features/spaces";

export function DirectRoot({ accountId }: { accountId: string | undefined }) {
  useEffect(() => {
    useDirectAccount.setState({ userId: accountId });
  }, [accountId]);
  useStatusUpdates(accountId);
  useProfileUpdates(accountId);
  useEffect(() => {
    if (!accountId) return;
    let cancelled = false;
    void directAPI
      .notices()
      .then((notices) => {
        for (const notice of notices) {
          if (cancelled) return;
          if (notice.kind === "personal_space_private") {
            const owner = notice.payload.owner_username ?? "Someone";
            notify({
              message: `${owner}'s Space is now their private Personal, so you're no longer in it.`,
            });
          }
          void directAPI.markNoticeSeen(notice.id).catch(() => undefined);
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [accountId]);
  return accountId ? (
    <>
      <IncomingCallHost />
      <MessageNotifier accountId={accountId} />
      <TaskNotifier accountId={accountId} />
    </>
  ) : null;
}
