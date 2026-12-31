import { useMemo, useRef, useState } from "react";
import { Cpu } from "lucide-react";
import { useNavigate } from "react-router-dom";
import {
  BotIcon,
  ChannelWelcome,
  ChoiceList,
  ComposerDock,
  EmptyState,
  PaneLoading,
  QuestionPanel,
  composerScrollClass,
  type ChoiceListOption,
} from "@misty-ui/desktop";
import {
  botManners,
  botSetupQuestions,
  computersForBots,
  engineOn,
  firstBotCard,
  setupSteps,
  suggestBotNames,
  type BotSetupAnswers,
  type BotSetupStep,
} from "@misty/work/bots/botSetup";
import type { GlobalAiMessage } from "@misty/work/conversation/conversationTypes";
import { AgentConversationTranscript } from "@/features/agents/transcript";
import { changeChatRole } from "@/features/agents/role-change";
import { useBotsStore } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";
import { errorText } from "@/shared/lib/format";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/build-page/workspaces/ThreadComposer";
import { createBot } from "./botCards";
import { botsPath } from "./botChats";
import { computerOf, type Computers } from "./useComputers";

const placeholders: Record<BotSetupStep, string> = {
  job: "Say it in your own words",
  name: "Or type another name",
  manner: "Or describe it yourself",
  computer: "",
};

const noWork = () => undefined;

/** Making a Bot is a short chat. It asks for a folder, a website or a team later, the first time it needs one. */
export function NewBotChat({
  account,
  computers,
  seedTitle,
  fromThread,
  seedJob,
}: {
  account: string;
  computers: Computers;
  seedTitle?: string;
  fromThread?: string;
  seedJob?: string;
}) {
  const navigate = useNavigate();
  const bots = useBotsStore((state) => state.botsById);
  const eligible = useMemo(
    () => computersForBots(computers.computers, computers.currentId),
    [computers.computers, computers.currentId],
  );
  const steps = setupSteps(eligible.length);
  const trimmedSeedTitle = seedTitle?.trim() || "";
  const trimmedSeedJob = seedJob?.trim() || "";
  const [answers, setAnswers] = useState<Partial<BotSetupAnswers>>(() => ({
    ...(trimmedSeedTitle ? { name: trimmedSeedTitle } : {}),
  }));
  const [draft, setDraft] = useState(() => trimmedSeedJob);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const seed = useRef(crypto.randomUUID()).current;
  const started = useRef(new Date().toISOString()).current;

  const given = (step: BotSetupStep) =>
    step === "computer"
      ? (eligible.find((item) => item.device_id === answers.device_id)?.name ?? "")
      : (answers[step] ?? "");
  const step = steps.find((item) => !given(item));
  const name = answers.name?.trim() || "New Bot";
  const agent = useMemo(
    () => ({ id: seed, name, engine: "" }) as unknown as AgentProfile,
    [name, seed],
  );

  const create = async (all: Partial<BotSetupAnswers>) => {
    const computer = eligible.find((item) => item.device_id === all.device_id) ?? eligible[0];
    const engine = computer && engineOn(computer);
    if (!computer || !engine) return;
    setBusy(true);
    setError("");
    try {
      const bot = await createBot({
        account,
        name: all.name ?? "",
        card: firstBotCard(
          { job: all.job ?? "", manner: all.manner ?? "", device_id: computer.device_id },
          engine,
        ),
      });
      if (fromThread) {
        await changeChatRole({
          account,
          conversationId: fromThread,
          targetRole: "bot",
          botId: bot.botId,
          label: bot.name,
        }).catch(() => undefined);
      }
      void navigate(botsPath({ bot: bot.botId }), { replace: true });
    } catch (reason) {
      setError(errorText(reason));
      setBusy(false);
    }
  };

  const answer = (value: string) => {
    const words = value.trim();
    if (!step || !words || busy) return;
    const next = { ...answers, [step === "computer" ? "device_id" : step]: words };
    setAnswers(next);
    setDraft("");
    if (steps.at(-1) === step) void create(next);
  };

  const options: ChoiceListOption[] =
    step === "name"
      ? suggestBotNames(
          answers.job ?? "",
          Object.values(bots).map((bot) => bot.name),
        ).map((label) => ({ label }))
      : step === "manner"
        ? botManners.map((manner) => ({ ...manner }))
        : step === "computer"
          ? eligible.map((item) => ({
              label: item.name,
              value: item.device_id,
              description: computerOf(computers, item.device_id).online ? "On now" : "Off now",
            }))
          : [];

  const messages = steps.flatMap<GlobalAiMessage>((item, at) => {
    const reached = !step || at <= steps.indexOf(step);
    if (!reached) return [];
    const line = (role: "user" | "assistant", content: string): GlobalAiMessage => ({
      id: `${seed}-${item}-${role}`,
      role,
      mode: "ask",
      content,
      createdAt: started,
      state: "completed",
    });
    const said = given(item);
    return [line("assistant", botSetupQuestions[item]), ...(said ? [line("user", said)] : [])];
  });

  if (!computers.loaded && !eligible.length) return <PaneLoading label="Loading your computers" />;
  if (!eligible.length)
    return (
      <EmptyState
        icon={Cpu}
        title="A Bot needs a computer with a signed-in agent"
        line="Sign in to Claude Code or Codex on the computer it should live on."
        explain
        action={{
          label: "Open Hub",
          onClick: () => void navigate(`${globalPagePath("hub")}?part=agents`),
        }}
      />
    );
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col">
      <div
        className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
      >
        <div className="px-4">
          <ChannelWelcome
            mark={<BotIcon state={busy ? "working" : "idle"} seed={seed} className="size-10" />}
            title={name}
            line="A Bot is an agent with a job of its own. It keeps at it on a schedule, even when you’re away."
          />
        </div>
        <AgentConversationTranscript
          showCreate={false}
          onCreate={noWork}
          view={{
            personal: true,
            conversation: {
              id: seed,
              agentId: seed,
              title: name,
              createdAt: started,
              updatedAt: started,
              messages,
              remote: true,
            },
            agent,
            working: busy,
            onRetry: noWork,
          }}
        />
      </div>
      <ComposerDock column>
        {options.length && step ? (
          <QuestionPanel label={botSetupQuestions[step]} title={botSetupQuestions[step]}>
            <ChoiceList
              label={botSetupQuestions[step]}
              options={options}
              selected={[]}
              onSelect={answer}
              disabled={busy}
            />
          </QuestionPanel>
        ) : null}
        {step === "computer" || !step ? (
          error ? (
            <QuestionPanel label="Making the Bot" title="It couldn’t be made" error={error}>
              <ChoiceList
                label="Try again"
                options={[{ label: "Try again" }]}
                selected={[]}
                onSelect={() => void create(answers)}
                disabled={busy}
              />
            </QuestionPanel>
          ) : null
        ) : (
          <ThreadComposer
            value={draft}
            setDraft={setDraft}
            textareaRef={textareaRef}
            working={false}
            onSubmit={() => answer(draft)}
            disabled={busy}
            placeholder={placeholders[step]}
          />
        )}
      </ComposerDock>
    </div>
  );
}
