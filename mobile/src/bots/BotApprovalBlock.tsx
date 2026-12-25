import { approvalReach, type BotApprovalQuestion } from "@misty/work/bots/bot_job_types";
import { Button, Notice, PhoneBotApprovalCard, type BotApprovalDecision } from "@misty/ui-native";
import { ShieldCheck } from "lucide-react-native";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots, type ApprovalDecisionChoice } from "@/model/bot_store";
import { useDeviceTrust } from "@/model/device_trust_store";

/**
 * Renders a live cross-device Bot approval question with `<PhoneBotApprovalCard>` plus the
 * "Always for this Bot" option, signing every answer with Face ID / passcode.
 */
export function BotApprovalBlock({
  question,
  botName,
  botSeed,
  botVariant,
}: {
  question: BotApprovalQuestion;
  botName: string;
  botSeed?: string;
  botVariant?: string;
}) {
  const { doing, problem, setProblem, run } = useDoing();
  const devices = useDeviceTrust((state) => state.devices);
  const job = useBots((state) =>
    state.jobsByBot[question.bot_id]?.find((item) => item.id === question.job_id),
  );
  const deviceName =
    devices.find((device) => device.device_id === job?.device_id)?.name ||
    job?.device_id ||
    "Your computer";

  const detailText = [
    question.action && `Action: ${question.action.replace(/[._]/g, " ")}`,
    question.audience && `Audience: ${question.audience}`,
    ...Object.entries(question.details ?? {}).map(([name, value]) => {
      const label = name.replace(/_/g, " ");
      return `${label.charAt(0).toUpperCase()}${label.slice(1)}: ${typeof value === "string" ? value : JSON.stringify(value)}`;
    }),
  ]
    .filter(Boolean)
    .join("\n");

  const warning =
    question.taint_sources.length > 0
      ? `This run read outside or private input (${question.taint_sources.join(", ")}). Check carefully before allowing.`
      : undefined;

  const submit = (choice: ApprovalDecisionChoice) =>
    void run(choice, () => useBots.getState().answerQuestion(question.id, choice));

  const mapCardDecision = (decision: BotApprovalDecision): ApprovalDecisionChoice => {
    switch (decision) {
      case "allow_once":
        return "allowed_once";
      case "allow_for_run":
        return "allowed_run";
      case "deny":
        return "refused";
    }
  };

  return (
    <View className="gap-2">
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
        />
      ) : null}
      <PhoneBotApprovalCard
        request={{
          id: question.id,
          botName,
          botSeed: botSeed ?? question.bot_id,
          botVariant,
          question: question.summary,
          sourceDevice: deviceName,
          detail: detailText || undefined,
          warning,
        }}
        busy={Boolean(doing)}
        onDecide={(decision) => submit(mapCardDecision(decision))}
      />
      {approvalReach(question.action) === "always" ? (
        <View className="flex-row justify-end px-1">
          <Button
            size="sm"
            variant="quiet"
            icon={ShieldCheck}
            label="Always for this Bot"
            busy={doing === "allowed_always"}
            disabled={Boolean(doing)}
            onPress={() => submit("allowed_always")}
          />
        </View>
      ) : null}
    </View>
  );
}
