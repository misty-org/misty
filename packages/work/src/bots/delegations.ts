import { askApp } from "../host/app_requests";
import {
  hostBotDelegationAnswer,
  hostBotDelegationCancel,
  hostBotDelegationDispatch,
  hostBotDelegationEvent,
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  hostSubscribe,
} from "../host/host_requests";
import type {
  ApprovalDecisionValue,
  HostStreamEvent,
  HostStreamHandle,
  HostSubscribeInitial,
} from "../host/host_types";
import type { BotRecord } from "./bot_identity";
import { botRunEvent, type BotRunEvent } from "./bot_runs";
import {
  fromDurableDelegation,
  makeBotId,
  type BotDelegationRecord,
  type BotDelegationStatus,
} from "./bot_records";

export interface DispatchDelegationInput {
  botId: string;
  /** The Bot's own computer, which keeps what it handed over. */
  botHostDeviceId?: string;
  parentRequestId: string;
  childRequestId?: string;
  targetDeviceId: string;
  targetDeviceName?: string;
  targetWorkspaceId: string;
  targetWorkspaceName: string;
  targetSessionId: string;
  provider: string;
  model?: string;
  location?: string;
  instructions?: string;
  prompt: string;
}

/** A new piece of work a Bot's owner hands to one of their workspaces. */
export function handedTo(
  bot: BotRecord,
  target: {
    computer: { id: string; name: string };
    workspace: { id: string; name: string };
    folder?: string;
  },
  prompt: string,
): DispatchDelegationInput {
  const childRequestId = makeBotId("child");
  return {
    botId: bot.botId,
    botHostDeviceId: bot.deviceId,
    parentRequestId: makeBotId("parent"),
    childRequestId,
    targetDeviceId: target.computer.id,
    targetDeviceName: target.computer.name,
    targetWorkspaceId: target.workspace.id,
    targetWorkspaceName: target.workspace.name,
    targetSessionId: `sess_${target.workspace.id}_${childRequestId}`,
    provider: bot.provider,
    model: bot.model || undefined,
    location: target.folder,
    prompt,
  };
}

export const delegationStates: Record<
  BotDelegationStatus,
  { label: string; tone?: "green" | "amber" | "red" }
> = {
  accepted: { label: "Accepted", tone: "amber" },
  running: { label: "Running", tone: "amber" },
  needs_input: { label: "Needs input", tone: "red" },
  completed: { label: "Completed", tone: "green" },
  failed: { label: "Failed", tone: "red" },
  canceled: { label: "Canceled" },
  offline_blocked: { label: "Offline", tone: "red" },
};

export const delegationIsOpen = ({ status }: BotDelegationRecord) =>
  status === "accepted" || status === "running" || status === "needs_input";

const asString = (value: unknown) => (typeof value === "string" ? value : undefined);

/** What a delegation is after its computer reported something. */
export function delegationAfter(
  record: BotDelegationRecord,
  { kind, payload }: BotRunEvent,
): BotDelegationRecord {
  const next: BotDelegationRecord = { ...record, needsReview: false, updatedAt: Date.now() };
  switch (kind) {
    case "running":
      return { ...next, status: "running" };
    case "text_delta":
      return {
        ...next,
        status: "running",
        output: `${record.output}${asString(payload.delta) ?? ""}`,
      };
    case "message":
      return { ...next, status: "running", output: asString(payload.text) ?? "" };
    case "approval_request": {
      const requestId = asString(payload.approval_id) ?? makeBotId("apr");
      const known = record.pendingApprovals.some((item) => item.requestId === requestId);
      return {
        ...next,
        status: "needs_input",
        pendingApprovals: known
          ? record.pendingApprovals
          : [
              ...record.pendingApprovals,
              {
                requestId,
                tool: asString(payload.tool) ?? "permission",
                summary: asString(payload.summary) ?? "Approval required",
                status: "pending",
              },
            ],
      };
    }
    case "approval_decision": {
      const decision = (asString(payload.decision) ?? "allow_once") as ApprovalDecisionValue;
      const pendingApprovals = record.pendingApprovals.map((item) =>
        item.requestId === asString(payload.approval_id)
          ? { ...item, status: "decided" as const, decision }
          : item,
      );
      return {
        ...next,
        pendingApprovals,
        status: pendingApprovals.every((item) => item.status === "decided")
          ? "running"
          : next.status,
      };
    }
    case "completed":
      return { ...next, status: "completed", output: asString(payload.text) || record.output };
    case "failed":
      return {
        ...next,
        status: "failed",
        error: asString(payload.error) || "The work that was handed off failed.",
      };
    case "canceled":
      return { ...next, status: "canceled" };
    default:
      return next;
  }
}

const refuses = (decision: ApprovalDecisionValue) =>
  decision === "deny" || decision === "deny_with_note" || decision === "cancel";

export interface DelegationRecords {
  all: () => readonly BotDelegationRecord[];
  put: (record: BotDelegationRecord) => void;
}

/**
 * Hands a Bot's work to workspaces on the owner's other computers and follows it. Each app keeps the records in its
 * own store. Work for a computer that is offline is blocked there and never goes to another one.
 */
export function createDelegations(
  records: DelegationRecords,
  computer: (id: string) => { name: string; online: boolean } | undefined,
) {
  const streams = new Map<string, HostStreamHandle<HostSubscribeInitial>>();
  const find = (id: string) => records.all().find((item) => item.delegationId === id);
  const change = (id: string, edit: Partial<BotDelegationRecord>) => {
    const record = find(id);
    if (record) records.put({ ...record, ...edit, updatedAt: Date.now() });
  };
  const close = (id: string) => {
    const stream = streams.get(id);
    streams.delete(id);
    stream?.close();
  };

  function hear(id: string, event: HostStreamEvent) {
    const record = find(id);
    if (!record || !delegationIsOpen(record)) return;
    const said = botRunEvent(event, record.targetSessionId, record.runId, record.botId);
    if (!said) return;
    const next = delegationAfter(record, said);
    if (!delegationIsOpen(next)) close(id);
    records.put(next);
    if (next.botHostDeviceId)
      void hostBotDelegationEvent(next.botHostDeviceId, {
        delegation_id: id,
        kind: said.kind,
        payload: said.payload,
      }).catch(() => undefined);
  }

  /** Follows work that is still going. How it ended while nobody listened isn't known, so it asks to be checked. */
  async function watch(id: string) {
    const record = find(id);
    if (!record || !delegationIsOpen(record) || streams.has(id)) return;
    const stream = await hostSubscribe(record.targetDeviceId, {
      onData: (event) => hear(id, event),
      onClose: () => {
        streams.delete(id);
        const left = find(id);
        if (left && delegationIsOpen(left)) change(id, { needsReview: true });
      },
    });
    streams.set(id, stream);
  }

  async function dispatch(input: DispatchDelegationInput): Promise<BotDelegationRecord> {
    const childRequestId =
      input.childRequestId?.trim() ||
      `del_${input.parentRequestId}_${input.targetDeviceId}_${input.targetWorkspaceId}`;
    // The same request never starts a second run.
    const known = records
      .all()
      .find(
        (item) =>
          item.botId === input.botId &&
          item.parentRequestId === input.parentRequestId &&
          item.childRequestId === childRequestId,
      );
    if (known) return known;

    const now = Date.now();
    const target = computer(input.targetDeviceId);
    const targetDeviceName = input.targetDeviceName?.trim() || target?.name || input.targetDeviceId;
    const online = Boolean(target?.online);
    // Asked first, so the agent never starts in another folder than the workspace's.
    const location =
      input.location ??
      (online
        ? (
            await askApp(input.targetDeviceId, "workspace.terminal", {
              workspace: input.targetWorkspaceId,
            })
          ).folder
        : undefined);
    let record: BotDelegationRecord = {
      delegationId: makeBotId("dlg"),
      botId: input.botId,
      botHostDeviceId: input.botHostDeviceId,
      parentRequestId: input.parentRequestId,
      childRequestId,
      runId: makeBotId("drun"),
      targetDeviceId: input.targetDeviceId,
      targetDeviceName,
      targetWorkspaceId: input.targetWorkspaceId,
      targetWorkspaceName: input.targetWorkspaceName,
      targetSessionId: input.targetSessionId,
      provider: input.provider,
      model: input.model,
      location,
      prompt: input.prompt,
      status: online ? "accepted" : "offline_blocked",
      output: "",
      error: online
        ? undefined
        : `"${targetDeviceName}" is offline or remote control is off. Nothing was sent to another computer.`,
      pendingApprovals: [],
      createdAt: now,
      updatedAt: now,
    };
    if (input.botHostDeviceId) {
      // The Bot's computer keeps it before anything runs, so a lost connection never starts it twice.
      const kept = await hostBotDelegationDispatch(input.botHostDeviceId, {
        delegation_id: record.delegationId,
        bot_id: record.botId,
        parent_request_id: record.parentRequestId,
        child_request_id: childRequestId,
        run_id: record.runId,
        target_device_id: record.targetDeviceId,
        target_device_name: targetDeviceName,
        target_workspace_id: record.targetWorkspaceId,
        target_workspace_name: record.targetWorkspaceName,
        target_session_id: record.targetSessionId,
        provider: record.provider,
        model: record.model,
        location: record.location,
        prompt: record.prompt,
        target_online: online,
        target_revoked: !target,
      }).catch(() => null);
      if (kept?.delegation) record = fromDurableDelegation(kept.delegation, input.botHostDeviceId);
      if (kept?.idempotent_replay) {
        records.put(record);
        return record;
      }
    }
    records.put(record);
    if (!online) return record;

    const id = record.delegationId;
    // Listens before the turn starts. If that fails, starting it says why.
    await watch(id).catch(() => undefined);
    try {
      const answer = await hostRemoteTurnStart(record.targetDeviceId, {
        session: record.targetSessionId,
        run_id: record.runId,
        request_id: childRequestId,
        client_message_id: childRequestId,
        provider: record.provider,
        model: record.model,
        location: record.location,
        instructions: input.instructions,
        prompt: record.prompt,
      });
      if (!answer.accepted) {
        close(id);
        change(id, {
          status: "failed",
          error: answer.message || `${targetDeviceName} refused the work.`,
        });
      } else if (answer.run_id && answer.run_id !== record.runId)
        change(id, { runId: answer.run_id });
    } catch (cause) {
      close(id);
      change(id, {
        status: "failed",
        error: cause instanceof Error ? cause.message : String(cause),
      });
    }
    return find(id) ?? record;
  }

  async function answer(
    id: string,
    requestId: string,
    decision: ApprovalDecisionValue,
    given?: string,
  ) {
    const record = find(id);
    if (!record) return;
    const note = given?.trim() || undefined;
    if (record.botHostDeviceId)
      await hostBotDelegationAnswer(record.botHostDeviceId, {
        delegation_id: id,
        request_id: requestId,
        decision,
        note,
      });
    await hostRemoteTurnAnswer(record.targetDeviceId, {
      session: record.targetSessionId,
      request_id: requestId,
      answer: { kind: "approval", answer: note ? { decision, note } : { decision } },
    });
    const latest = find(id);
    if (!latest) return;
    const pendingApprovals = latest.pendingApprovals.map((item) =>
      item.requestId === requestId ? { ...item, status: "decided" as const, decision } : item,
    );
    const decided = pendingApprovals.every((item) => item.status === "decided");
    if (refuses(decision)) close(id);
    change(id, {
      pendingApprovals,
      status: refuses(decision) ? "canceled" : decided ? "running" : latest.status,
    });
  }

  async function cancel(id: string) {
    const record = find(id);
    if (!record) return;
    close(id);
    if (record.botHostDeviceId)
      await hostBotDelegationCancel(record.botHostDeviceId, id).catch(() => undefined);
    await hostStopTurn(record.targetDeviceId, {
      session: record.targetSessionId,
      run_id: record.runId,
    }).catch(() => undefined);
    change(id, { status: "canceled" });
  }

  return {
    dispatch,
    hear,
    watch,
    answer,
    cancel,
    closeAll: () => [...streams.keys()].forEach(close),
  };
}
