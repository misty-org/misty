import type { ServerRequest } from "../conversation/conversations_api";
import type { ApprovalDecisionValue } from "../host/host_types";
import { createBotExchangesApi } from "./bot_exchanges_api";
import type { BotExchangeRecord, BotExchangeState } from "./bot_exchange_types";
import type { BotRecord } from "./bot_identity";
import { makeBotId, type BotDelegationRecord, type BotDelegationStatus } from "./bot_records";
import type { BotRunEvent } from "./bot_runs";

export interface DispatchDelegationInput {
  botId: string;
  targetBotId?: string;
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
  spaceIds?: string[];
  prompt: string;
}

/** Builds a delegation payload targeting a specific computer and workspace without fallback. */
export function workOn(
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

export const exchangeStates: Record<
  BotExchangeState,
  { label: string; tone?: "green" | "amber" | "red" }
> = {
  pending_approval: { label: "Needs approval", tone: "amber" },
  queued: { label: "Queued", tone: "amber" },
  running: { label: "Running", tone: "amber" },
  completed: { label: "Completed", tone: "green" },
  refused: { label: "Refused", tone: "red" },
  expired: { label: "Expired" },
  canceled: { label: "Canceled" },
};

export const delegationIsOpen = ({ status }: BotDelegationRecord) =>
  status === "accepted" || status === "running" || status === "needs_input";

export const exchangeIsOpen = ({ state }: BotExchangeRecord) =>
  state === "pending_approval" || state === "queued" || state === "running";

const asString = (value: unknown) => (typeof value === "string" ? value : undefined);

/** Advances a delegation record after a run stream event. */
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
        error: asString(payload.error) || "The work on that device failed.",
      };
    case "canceled":
      return { ...next, status: "canceled" };
    default:
      return next;
  }
}

/** Server-backed Bot exchange helper replacing legacy dedicated-host delegation orchestration. */
export function createBotDelegationClient(request: ServerRequest) {
  const exchanges = createBotExchangesApi(request);
  return {
    list: (botId?: string) => exchanges.listExchanges(botId ? { botId } : undefined),
    get: (exchangeId: string) => exchanges.getExchange(exchangeId),
    ask: (fromBotId: string, toBotId: string, question: string, fromJobId?: string) =>
      exchanges.askBot({
        from_bot_id: fromBotId,
        to_bot_id: toBotId,
        question,
        ...(fromJobId ? { from_job_id: fromJobId } : {}),
      }),
    delegate: (input: {
      fromBotId: string;
      toBotId: string;
      prompt: string;
      spaceIds?: string[];
      fromJobId?: string;
      deviceId?: string;
    }) =>
      exchanges.delegateToBot({
        from_bot_id: input.fromBotId,
        to_bot_id: input.toBotId,
        prompt: input.prompt,
        ...(input.spaceIds ? { space_ids: input.spaceIds } : {}),
        ...(input.fromJobId ? { from_job_id: input.fromJobId } : {}),
        ...(input.deviceId ? { device_id: input.deviceId } : {}),
      }),
    cancel: (exchangeId: string) => exchanges.cancelExchange(exchangeId),
  };
}
