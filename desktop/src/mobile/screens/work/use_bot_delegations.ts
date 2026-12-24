import { useCallback, useEffect, useState } from "react";
import { notify } from "@misty/ui";
import {
  hostBotDelegationAnswer,
  hostBotDelegationCancel,
  hostBotStateGet,
  hostRemoteTurnAnswer,
  hostStopTurn,
  type ApprovalDecisionValue,
  type HostDurableBotDelegation,
} from "@/features/account/remote_devices";
import type { BotRecord } from "@/features/sessions/bots_store";
import { errorText } from "@/shared/lib/format";
import { useMobileBotThreadsStore } from "./mobile_bot_thread";

/**
 * What a Bot runs on the owner's devices, read from the Bot's own computer. `syncBot` reads
 * it again, along with the runs its schedules have started.
 */
export function useBotDelegations(bot: BotRecord | undefined, deviceOnline: boolean) {
  const [delegations, setDelegations] = useState<HostDurableBotDelegation[]>([]);

  const syncBot = useCallback(async () => {
    if (!bot || !bot.deviceId) return;
    const saved = await hostBotStateGet(bot.deviceId, bot.botId).catch(() => null);
    if (!saved) return;
    setDelegations(saved.delegations ?? []);
    useMobileBotThreadsStore.getState().showScheduledRuns(bot, saved.scheduled_runs ?? []);
  }, [bot]);

  useEffect(() => {
    if (deviceOnline) void syncBot();
  }, [deviceOnline, syncBot]);

  const answerDelegation = useCallback(
    async (
      delegation: HostDurableBotDelegation,
      approvalRequestId: string,
      decision: ApprovalDecisionValue,
    ) => {
      if (!bot || !bot.deviceId || !deviceOnline) return;
      try {
        const res = await hostBotDelegationAnswer(bot.deviceId, {
          delegation_id: delegation.delegation_id,
          request_id: approvalRequestId,
          decision,
        });
        await hostRemoteTurnAnswer(delegation.target_device_id, {
          session: delegation.target_session_id,
          request_id: approvalRequestId,
          answer: { kind: "approval", answer: { decision } },
        }).catch(() => undefined);
        if (res?.delegation) {
          setDelegations((prev) =>
            prev.map((d) =>
              d.delegation_id === res.delegation.delegation_id ? res.delegation : d,
            ),
          );
        }
      } catch (reason) {
        notify({ message: errorText(reason), tone: "error" });
      }
    },
    [bot, deviceOnline],
  );

  const cancelDelegation = useCallback(
    async (delegation: HostDurableBotDelegation) => {
      if (!bot || !bot.deviceId || !deviceOnline) return;
      try {
        const res = await hostBotDelegationCancel(bot.deviceId, delegation.delegation_id);
        await hostStopTurn(delegation.target_device_id, {
          session: delegation.target_session_id,
          run_id: delegation.run_id,
        }).catch(() => undefined);
        if (res?.delegation) {
          setDelegations((prev) =>
            prev.map((d) =>
              d.delegation_id === res.delegation.delegation_id ? res.delegation : d,
            ),
          );
        }
      } catch (reason) {
        notify({ message: errorText(reason), tone: "error" });
      }
    },
    [bot, deviceOnline],
  );

  return { delegations, syncBot, answerDelegation, cancelDelegation };
}
