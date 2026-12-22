import { invoke } from "@tauri-apps/api/core";
import {
  generateTurnRequestId,
  normalizeRequestAnswer,
  type HostRemoteTurnAck,
  type HostRemoteTurnStartParams,
  type RemoteTurnAnswerInput,
} from "./host_transport";

/** Desktop-only SSH bridge turn dispatch (never reachable from mobile). */
export async function hostBridgeTurnStart(
  bridgeId: string,
  params: HostRemoteTurnStartParams,
): Promise<HostRemoteTurnAck> {
  const requestId =
    params.request_id?.trim() || params.client_message_id?.trim() || generateTurnRequestId();
  const res = await invoke<HostRemoteTurnAck>("host_bridge_turn_start", {
    bridgeId,
    session: params.session,
    runId: params.run_id,
    provider: params.provider,
    prompt: params.prompt,
    model: params.model ?? null,
    location: params.location ?? null,
    instructions: params.instructions ?? null,
    requestId,
    clientMessageId: params.client_message_id?.trim() || requestId,
  });
  return {
    accepted: Boolean(res.accepted),
    session: res.session ?? params.session,
    run_id: res.run_id ?? params.run_id,
    request_id: res.request_id ?? requestId,
    ...(res.outcome !== undefined ? { outcome: res.outcome } : {}),
    ...(res.message !== undefined ? { message: res.message } : {}),
  };
}

/** Desktop-only SSH bridge approval decision (never reachable from mobile). */
export function hostBridgeTurnAnswer(
  bridgeId: string,
  params: { session: string; request_id: string; answer: RemoteTurnAnswerInput },
): Promise<{ ok: boolean; session: string; request_id: string }> {
  return invoke<{ ok: boolean; session: string; request_id: string }>(
    "host_bridge_turn_answer",
    {
      bridgeId,
      session: params.session,
      requestId: params.request_id,
      answer: normalizeRequestAnswer(params.answer),
    },
  );
}
