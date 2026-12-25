import { useEffect, useState } from "react";
import { ShieldAlert } from "lucide-react";
import { Badge, Button, FieldError, PropertyList, Surface, Text, notify } from "@misty/ui";
import { createBotJobsApi } from "@misty/work/bots/bot_jobs_api";
import { approvalReach, type BotApprovalQuestion } from "@misty/work/bots/bot_job_types";
import { saveSignedBot } from "@misty/work/bots/bots_api";
import {
  DOMAIN_BOT_APPROVAL,
  DOMAIN_BOT_CARD,
  botApprovalSignPayload,
  botCardSignPayload,
} from "@misty/work/devices/signed_records";
import { apiRequest } from "@/api/client/request";
import { useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { checkBiometricAvailability, signDeviceRecordWithBiometrics } from "@/native/agent_control";
import { errorText } from "@/shared/lib/format";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { useBotControllerStore } from "./bot_controller";

export function BotApprovalBanner({
  bot,
  questions,
}: {
  bot: StoredBotRecord;
  questions: readonly BotApprovalQuestion[];
}) {
  const currentDeviceId = useCurrentDeviceId();
  const [busyId, setBusyId] = useState<string | null>(null);
  const [errorById, setErrorById] = useState<Record<string, string>>({});

  const [now, setNow] = useState(() => Date.now());
  const pending = questions.filter(
    (q) => q.state === "pending" && !(Date.parse(q.expires_at) <= now),
  );
  // An answer after this time reaches nobody, so the card goes away.
  const nextExpiry = Math.min(...pending.map((q) => Date.parse(q.expires_at) || Infinity));
  useEffect(() => {
    if (!Number.isFinite(nextExpiry)) return;
    const timer = window.setTimeout(
      () => setNow(Date.now()),
      Math.min(Math.max(nextExpiry - Date.now(), 0) + 50, 60_000),
    );
    return () => window.clearTimeout(timer);
  }, [nextExpiry, now]);
  if (pending.length === 0) return null;

  async function answer(
    question: BotApprovalQuestion,
    decision: "refused" | "allowed_once" | "allowed_run" | "allowed_always",
  ) {
    setBusyId(question.id);
    setErrorById((prev) => {
      const next = { ...prev };
      delete next[question.id];
      return next;
    });
    const jobsApi = createBotJobsApi(apiRequest);
    try {
      const accountId = bot.account || "local";

      if (decision === "allowed_always") {
        const bio = await checkBiometricAvailability();
        if (!bio.can_raise_bot_powers) {
          throw new Error(
            bio.reason ||
              "Allowing always raises this Bot's powers and requires Touch ID or Face ID on a Mac or phone.",
          );
        }
        const nextActions = bot.card.approved_actions.includes(question.action)
          ? bot.card.approved_actions
          : [...bot.card.approved_actions, question.action];
        const nextCard = { ...bot.card, approved_actions: nextActions };
        const nextVersion = (bot.card_version || 1) + 1;

        const signedCard = await signDeviceRecordWithBiometrics({
          accountId,
          domain: DOMAIN_BOT_CARD,
          payloadJson: botCardSignPayload(bot.botId, nextVersion, nextCard),
          version: nextVersion,
          reason: `Always allow ${question.action} for ${bot.name}`,
          requireBiometric: true,
        });

        const updatedBot = await saveSignedBot(apiRequest, {
          id: bot.botId,
          default_device_id: bot.default_device_id,
          usual_space_id: bot.usual_space_id,
          name: bot.name,
          avatar: bot.avatar ?? "",
          thread_id: bot.sessionId,
          provider: bot.provider,
          model: bot.model,
          instructions: bot.instructions,
          permission_mode: bot.permission_mode,
          daily_minutes_limit: bot.daily_minutes_limit,
          daily_usd_limit_cents: bot.daily_usd_limit_cents,
          card: nextCard,
          card_version: nextVersion,
          card_signature: signedCard.signature,
          signed_by_device_id: signedCard.signer_device_id,
          expected_revision: bot.revision,
        });
        useBotsStore.getState().applySignedBot(updatedBot);
      }

      const signedApproval = await signDeviceRecordWithBiometrics({
        accountId,
        domain: DOMAIN_BOT_APPROVAL,
        payloadJson: botApprovalSignPayload(question.id, decision),
        version: 1,
        reason:
          decision === "refused"
            ? `Refuse ${question.action} for ${bot.name}`
            : `Approve ${question.action} for ${bot.name}`,
        requireBiometric: true,
      });

      await jobsApi.answerQuestion(question.id, {
        decision,
        device_id: currentDeviceId || signedApproval.signer_device_id || undefined,
        answer_signature: signedApproval.signature,
      });
      useBotControllerStore.getState().removeQuestion(bot.botId, question.id);
    } catch (err) {
      const msg = errorText(err);
      setErrorById((prev) => ({ ...prev, [question.id]: msg }));
      notify({ tone: "error", message: msg });
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div
      className="flex max-h-[50%] shrink-0 flex-col gap-2 overflow-y-auto px-4 py-2"
      data-slot="bot-approval-banners"
    >
      {pending.map((q) => {
        const isBusy = busyId === q.id;
        const reach = approvalReach(q.action);
        const detailsList = Object.entries(q.details ?? {}).map(([label, val]) => ({
          label,
          value: typeof val === "string" ? val : JSON.stringify(val),
        }));
        return (
          <Surface
            key={q.id}
            tone="card"
            edge="hairline"
            state="waiting"
            radius="xl"
            data-testid={`bot-approval-question-${q.id}`}
            className="flex shrink-0 flex-col gap-3 p-4"
          >
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 items-start gap-2">
                <ShieldAlert aria-hidden="true" />
                <div className="flex min-w-0 flex-col gap-0.5">
                  <Text size="control" weight="semibold" tone="bright" wrap>
                    {q.summary || q.action}
                  </Text>
                  <Text size="meta" tone="muted">
                    {q.action}
                  </Text>
                </div>
              </div>
              {q.audience && q.audience !== "owneronly" ? (
                <Badge variant="outline">{q.audience}</Badge>
              ) : null}
            </div>

            {q.taint_sources.length > 0 ? (
              <div className="flex flex-wrap gap-1.5">
                {q.taint_sources.map((src) => (
                  <Badge key={src} tone="amber">
                    {src}
                  </Badge>
                ))}
              </div>
            ) : null}

            {detailsList.length > 0 ? (
              <div className="max-h-40 overflow-y-auto">
                <PropertyList label="Approval details" layout="info" items={detailsList} />
              </div>
            ) : null}

            {errorById[q.id] ? <FieldError message={errorById[q.id]} /> : null}

            <div className="flex items-center justify-between gap-2 pt-1">
              <Button
                size="sm"
                variant="danger"
                disabled={isBusy}
                onClick={() => void answer(q, "refused")}
              >
                Don’t allow
              </Button>
              <div className="flex items-center gap-1.5">
                <Button
                  size="sm"
                  variant={reach === "always" ? "secondary" : "primary"}
                  disabled={isBusy}
                  onClick={() => void answer(q, "allowed_once")}
                >
                  Allow once
                </Button>
                {reach === "once" ? null : (
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={isBusy}
                    onClick={() => void answer(q, "allowed_run")}
                  >
                    Allow for this run
                  </Button>
                )}
                {reach === "always" ? (
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={isBusy}
                    onClick={() => void answer(q, "allowed_always")}
                  >
                    Always for this Bot
                  </Button>
                ) : null}
              </div>
            </div>
          </Surface>
        );
      })}
    </div>
  );
}
