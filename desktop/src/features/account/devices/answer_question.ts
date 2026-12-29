import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import type { BotApprovalQuestion } from "@misty/work/bots/bot_job_types";
import type { BotAnswer } from "@misty/work/bots/bot_answers";
import { DOMAIN_BOT_APPROVAL, botApprovalSignPayload } from "@misty/work/devices/signed_records";
import { apiRequest } from "@/api/client/request";
import { signDeviceRecordWithBiometrics } from "@/shared/lib/agent_control_port";

/** Answers what an agent or a Bot asked, signed by this device so its computer knows the owner answered. */
export async function answerQuestion(
  account: string,
  question: Pick<BotApprovalQuestion, "id" | "summary" | "action">,
  answer: BotAnswer,
): Promise<void> {
  const what = question.summary || question.action;
  const signed = await signDeviceRecordWithBiometrics({
    accountId: account || "local",
    domain: DOMAIN_BOT_APPROVAL,
    payloadJson: botApprovalSignPayload(question.id, answer),
    version: 1,
    reason: answer === "refused" ? `Don't allow: ${what}` : `Allow: ${what}`,
    requireBiometric: true,
  });
  await createBotJobsApi(apiRequest).answerQuestion(question.id, {
    decision: answer,
    device_id: signed.signerDeviceId,
    answer_signature: signed.signature,
  });
}
