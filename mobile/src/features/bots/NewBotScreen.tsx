import { BOT_PROVIDERS } from "@misty/agent-kit/bots/providerStatus";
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
} from "@misty/agent-kit/bots/botSetup";
import {
  BOT_SPRITES,
  BotIcon,
  Button,
  Field,
  GroupRow,
  PageHeader,
  PaneLoading,
  RowGroup,
  StepPage,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useDeviceTrust } from "@/state/deviceTrustStore";
import { useStore } from "@/state/store";
import type { Pages } from "@/app/shell/pages";

const own: Record<
  Exclude<BotSetupStep, "computer">,
  { label: string; hint?: string; limit: number }
> = {
  job: {
    label: "In your own words",
    hint: "Such as reading the news each morning and telling me what matters",
    limit: 4000,
  },
  name: { label: "Or type another name", limit: 80 },
  manner: { label: "Or describe it yourself", limit: 1000 },
};

/** Making a Bot is a few questions, one at a time. It asks for a folder, a website or a Space later, the first time it needs one. */
export function NewBotScreen({ navigation }: NativeStackScreenProps<Pages, "NewBot">) {
  const { devices, currentDeviceId, loaded, load, problem: unread } = useDeviceTrust();
  const online = useStore((state) => state.computers);
  const bots = useBots((state) => state.bots);
  const computers = computersForBots(devices, currentDeviceId);
  const steps = setupSteps(computers.length);
  const [at, setAt] = useState(0);
  const [answers, setAnswers] = useState<BotSetupAnswers>({
    job: "",
    name: "",
    manner: "",
    device_id: "",
  });
  const [typed, setTyped] = useState("");
  // It keeps the face it has while it is made, one no other Bot has when there is one left.
  const [avatar] = useState(() => {
    const free = BOT_SPRITES.filter((sprite) => !bots.some((bot) => bot.avatar === sprite.id));
    const from = free.length ? free : BOT_SPRITES;
    return from[Math.floor(Math.random() * from.length)]!.id;
  });
  const { doing, problem, setProblem, run } = useDoing();
  useEffect(() => void load(), [load]);

  if (!computers.length)
    return loaded || unread ? (
      <StepPage
        onBack={navigation.goBack}
        icon={<BotIcon variant={avatar} size={44} />}
        title="A Bot needs a computer with a signed-in agent"
        line={
          unread ??
          `Sign in to ${BOT_PROVIDERS.map(({ name }) => name).join(" or ")} on the computer it should live on.`
        }
        actions={
          <Button
            size="lg"
            variant="primary"
            label="Look again"
            busy={Boolean(doing)}
            onPress={() => void run("look", load)}
          />
        }
      />
    ) : (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="New Bot" onBack={navigation.goBack} />
        <PaneLoading label="Loading your computers" />
      </View>
    );

  const step = steps[Math.min(at, steps.length - 1)]!;
  const create = (all: BotSetupAnswers) => {
    const computer = computers.find((item) => item.device_id === all.device_id) ?? computers[0]!;
    void run("create", async () => {
      const { thread_id } = await useBots
        .getState()
        .createBot({
          name: all.name,
          avatar,
          card: firstBotCard(
            { ...all, device_id: computer.device_id },
            engineOn(computer) ?? "claude",
          ),
        });
      navigation.replace("Conversation", { id: thread_id });
    });
  };
  const goTo = (next: number, all = answers) => {
    setAt(next);
    setProblem(undefined);
    const to = steps[next];
    // What was picked from the list is marked there, so the field stays empty for it.
    setTyped(to === "job" ? all.job : "");
  };
  const answer = (value: string) => {
    const said = value.trim();
    if (!said || doing) return;
    const all = { ...answers, [step === "computer" ? "device_id" : step]: said };
    setAnswers(all);
    if (step === steps.at(-1)) create(all);
    else goTo(at + 1, all);
  };
  const back = () => (at ? goTo(at - 1) : navigation.goBack());
  const choices: { value: string; label: string; line?: string }[] =
    step === "name"
      ? suggestBotNames(
          answers.job,
          bots.map((bot) => bot.name),
        ).map((name) => ({ value: name, label: name }))
      : step === "manner"
        ? botManners.map(({ value, label, description }) => ({ value, label, line: description }))
        : step === "computer"
          ? computers.map((item) => ({
              value: item.device_id,
              label: item.name,
              line: online.find((one) => one.id === item.device_id)?.online ? "On now" : "Off now",
            }))
          : [];
  const last = step === steps.at(-1);
  const field = step === "computer" ? undefined : own[step];
  return (
    <StepPage
      onBack={doing ? undefined : back}
      steps={steps.length}
      current={at}
      icon={<BotIcon variant={avatar} size={44} state={doing ? "working" : "idle"} />}
      title={botSetupQuestions[step]}
      clear={step === "job" ? 100 : undefined}
      actions={
        problem && !typed.trim() ? (
          <Button
            size="lg"
            variant="primary"
            label="Try again"
            busy={Boolean(doing)}
            onPress={() => create(answers)}
          />
        ) : field ? (
          <Button
            size="lg"
            variant="primary"
            label={last ? "Create Bot" : "Continue"}
            busy={Boolean(doing)}
            disabled={!typed.trim()}
            onPress={() => answer(typed)}
          />
        ) : undefined
      }
    >
      {choices.length ? (
        // The rows line up with the heading and the field.
        <View className="-mx-3">
          <RowGroup>
            {choices.map((choice) => (
              <GroupRow
                key={choice.value}
                acts
                label={choice.label}
                line={choice.line}
                disabled={Boolean(doing)}
                onPress={() => answer(choice.value)}
              />
            ))}
          </RowGroup>
        </View>
      ) : null}
      {field ? (
        <Field
          key={step}
          autoFocus={step === "job"}
          label={field.label}
          hint={field.hint}
          value={typed}
          onChangeText={setTyped}
          maxLength={field.limit}
          multiline={step === "job"}
          className={step === "job" ? "max-h-60 min-h-28" : undefined}
          returnKeyType={step === "job" ? "default" : "go"}
          onSubmitEditing={step === "job" ? undefined : () => answer(typed)}
        />
      ) : null}
      {problem ? (
        <Text size="meta" tone="danger" className="px-1">{`It couldn’t be made. ${problem}`}</Text>
      ) : null}
    </StepPage>
  );
}
