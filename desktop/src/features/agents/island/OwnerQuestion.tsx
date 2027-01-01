import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  AgentLogo,
  Button,
  OptionSelect,
  PropertyList,
  QuestionPanel,
  SettingsRow,
  Text,
} from "@misty-ui/desktop";
import { answersFor, questionDetails, type BotAnswer } from "@misty/agent-kit/bots/botAnswers";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import { useAuth } from "@features/account";
import { answerQuestion } from "@features/account/remoteDevices";
import { engineDisplayName } from "@features/agents/engineCatalog";
import { errorText } from "@shared/lib/format";

export { useOpenQuestions } from "./openQuestions";

/** Reads the chosen agent engine from a start-agent question's details, if named. */
function chosenAgentOf(question: BotApprovalQuestion): string {
  if (question.action !== "agents.start") return "";
  const details = question.details ?? {};
  const direct = details.agent ?? details.engine ?? details.engine_id;
  if (typeof direct === "string" && direct.trim()) return direct.trim();
  const tasks = Array.isArray(details.tasks) ? details.tasks : [];
  for (const task of tasks) {
    if (!task || typeof task !== "object") continue;
    const item = task as Record<string, unknown>;
    const candidate = item.agent ?? item.engine ?? item.engine_id;
    if (typeof candidate === "string" && candidate.trim()) return candidate.trim();
  }
  return "";
}

/** One thing an agent or a Bot asks its owner. The owner's device signs the answer. */
export function OwnerQuestion({
  question,
  name,
  onAnswered,
  beforeAnswer,
  availableAgents,
  onSwitchAgent,
  actions,
  children,
}: {
  question: BotApprovalQuestion;
  /** Who asks. */
  name: string;
  onAnswered(id: string): void;
  /** What has to be saved before the answer goes out. */
  beforeAnswer?(answer: BotAnswer): Promise<void>;
  /** Installed chat-capable agents on the target computer, when the user may switch the chosen agent. */
  availableAgents?: readonly string[];
  /** Called when the user switches the agent on a start-agent question instead of allowing the original pick. */
  onSwitchAgent?(engineId: string): Promise<void> | void;
  /** Buttons in place of the usual answers. `answer` sends one. */
  actions?(tools: {
    busy: boolean;
    run(work: () => Promise<void>): void;
    answer(value: BotAnswer): Promise<void>;
  }): ReactNode;
  children?: ReactNode;
}) {
  const account = useAuth().user?.id ?? "";
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const originalAgent = chosenAgentOf(question);
  const [selectedAgent, setSelectedAgent] = useState(originalAgent);
  useEffect(() => setSelectedAgent(originalAgent), [originalAgent, question.id]);

  const agentOptions = useMemo(() => {
    if (question.action !== "agents.start") return [];
    const list = [...new Set([originalAgent, ...(availableAgents ?? [])].filter(Boolean))];
    return list.map((id) => ({
      value: id,
      icon: <AgentLogo agent={id} />,
      label: engineDisplayName(id),
    }));
  }, [availableAgents, originalAgent, question.action]);
  const agentChanged = Boolean(onSwitchAgent && selectedAgent && selectedAgent !== originalAgent);

  const run = (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    void work()
      .catch((reason: unknown) => setError(errorText(reason)))
      .finally(() => setBusy(false));
  };
  const answer = async (value: BotAnswer) => {
    if (agentChanged && value !== "refused") {
      await answerQuestion(account, question, "refused");
      await onSwitchAgent?.(selectedAgent);
      onAnswered(question.id);
      return;
    }
    await beforeAnswer?.(value);
    await answerQuestion(account, question, value);
    onAnswered(question.id);
  };

  const from = question.from.map((source) => source.name).filter(Boolean);
  const details = question.kind === "sign_in" ? [] : questionDetails(question);
  return (
    <QuestionPanel
      label={`${name} asks`}
      title={question.summary || question.action}
      error={error}
      actions={
        actions ? (
          actions({ busy, run, answer })
        ) : (
          <>
            <Button disabled={busy} onClick={() => run(() => answer("refused"))}>
              Don’t allow
            </Button>
            {answersFor(question).map(({ value, label }, at) => (
              <Button
                key={value}
                variant={at === 0 ? "primary" : "secondary"}
                disabled={busy}
                onClick={() => run(() => answer(value))}
              >
                {at === 0 && agentChanged ? `Use ${engineDisplayName(selectedAgent)}` : label}
              </Button>
            ))}
          </>
        )
      }
    >
      {children}
      {agentOptions.length > 1 && onSwitchAgent ? (
        <SettingsRow label="Agent">
          <OptionSelect
            aria-label="Agent"
            value={selectedAgent || agentOptions[0]!.value}
            disabled={busy}
            options={agentOptions}
            onValueChange={setSelectedAgent}
          />
        </SettingsRow>
      ) : null}
      {from.length ? (
        <Text size="meta" tone="muted" wrap>
          {`This would take something from ${from.join(", ")} outside.`}
        </Text>
      ) : null}
      {question.taint_sources.length ? (
        <Text size="meta" tone="waiting" wrap>
          {`It has read ${question.taint_sources.join(", ")}.`}
        </Text>
      ) : null}
      {details.length ? (
        <div className="max-h-40 overflow-y-auto">
          <PropertyList label="Details" layout="info" items={details} />
        </div>
      ) : null}
    </QuestionPanel>
  );
}
