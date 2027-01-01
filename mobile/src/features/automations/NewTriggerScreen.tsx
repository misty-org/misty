import { cronFromFriendly, validateCron } from "@misty/agent-kit/bots/scheduleTimes";
import {
  createTriggered,
  triggerAccounts,
  triggerEvents,
  triggerFolders,
  triggerService,
} from "@misty/agent-kit/build/triggers";
import {
  ActionSheet,
  Button,
  Field,
  FormBody,
  GroupRow,
  Notice,
  RowGroup,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Folder, Zap } from "lucide-react-native";
import { useRef, useState } from "react";
import { View } from "react-native";
import { SchedulePicker, nextRuns } from "./SchedulePicker";
import { useDoing } from "@/state/asked";
import { useBuild } from "@/state/buildFollow";
import { useStore } from "@/state/store";
import { newId } from "@/state/turnEvents";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { Part } from "@/features/build/chat_work/BuildPage";
import { eventName, kindIcons, kindNames, listWorkflows, type StartKind } from "./automationWords";
import { automationOf, missingIn, startFields, type AutomationForm } from "./newAutomation";

const kinds = Object.keys(kindNames) as StartKind[];
const THERE_ALREADY = "That workflow is there already.";

/** Lets an agent start by itself: when something happens in a connected service, a chat ends, or at set times. */
export function NewTriggerScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "NewTrigger">) {
  const { computerId } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const asked = useBuild(computer, "triggers", "new", async (host) => {
    const [accounts, folders] = await Promise.all([triggerAccounts(host), triggerFolders(host)]);
    return { accounts, folders };
  });
  // One form makes one workflow. A second try after a lost answer has the same ID, so it can't make another.
  const [id] = useState(newId);
  const tried = useRef(false);
  const [form, setForm] = useState<AutomationForm>(() => ({
    name: "",
    kind: "github_trigger",
    event: "opened",
    values: {},
    schedule: { kind: "weekdays", days: [1, 2, 3, 4, 5], hour: 9, minute: 0 },
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
    prompt: "",
  }));
  const [sheet, setSheet] = useState<"kind" | "event" | "account" | "folder">();
  const close = () => setSheet(undefined);
  const { doing, problem, setProblem, run } = useDoing();
  const change = (edit: Partial<AutomationForm>) => {
    setProblem(undefined);
    setForm((now) => ({ ...now, ...edit }));
  };

  const { kind } = form;
  const service = kind === "schedule" ? null : triggerService[kind];
  const events: readonly string[] = kind === "schedule" ? [] : triggerEvents[kind];
  const accounts = asked.answer?.accounts.filter((item) => item.service === service) ?? [];
  const account =
    accounts.find((item) => item.id === form.account) ??
    (accounts.length === 1 ? accounts[0] : undefined);
  const folders = asked.answer?.folders ?? [];
  const folder = folders.find((item) => item.path === form.folder);
  const suggested = kind === "schedule" ? "" : `${eventName(kind, form.event)}`;
  const whole: AutomationForm = {
    ...form,
    name: form.name.trim() || suggested,
    account: account?.id,
  };
  const missing = missingIn(whole);
  const checked = validateCron(cronFromFriendly(form.schedule));
  const next =
    kind === "schedule" && checked.valid && !missing
      ? nextRuns(checked.normalized, form.timezone)
      : [];

  const make = () =>
    void run("make", async () => {
      const ids = [id];
      const again = tried.current;
      tried.current = true;
      let why: string | undefined;
      try {
        const made = await createTriggered(
          automationOf(whole),
          () => ids.shift() ?? newId(),
          computerId,
        );
        if (!made.live) why = made.why ?? undefined;
      } catch (reason) {
        // The first try arrived and only its answer was lost.
        if (!again || !(reason instanceof Error) || reason.message !== THERE_ALREADY) throw reason;
        if (!(await listWorkflows(computerId)).some((item) => item.id === id)) throw reason;
      }
      navigation.replace("Trigger", { computerId, workflowId: id, why });
    });

  return (
    <>
      <AskedPage
        title="New automation"
        line={computer?.name}
        onBack={navigation.goBack}
        label="Reading what is connected"
        computer={computer}
        nowhere="That computer was removed"
        asked={asked}
        problem={problem}
      >
        {() => (
          <FormBody
            contentStyle={{ paddingTop: 13.5, paddingBottom: 18, gap: 18 }}
            footClassName="px-3"
            foot={
              <>
                {missing && form.prompt.trim() ? (
                  <Text size="meta" tone="muted" className="px-1 pb-2">
                    {missing}
                  </Text>
                ) : null}
                <Button
                  size="lg"
                  variant="primary"
                  label="Turn on"
                  busy={Boolean(doing)}
                  disabled={Boolean(missing) || Boolean(doing) || !computer?.online}
                  onPress={make}
                />
              </>
            }
          >
            <Part title="When">
              <RowGroup>
                <GroupRow
                  icon={kindIcons[kind] ?? Zap}
                  label="Starts from"
                  value={kindNames[kind]}
                  acts
                  onPress={() => setSheet("kind")}
                />
                {kind === "schedule" ? null : (
                  <GroupRow
                    label="What happens"
                    value={eventName(kind, form.event)}
                    acts
                    onPress={() => setSheet("event")}
                  />
                )}
                {service && accounts.length ? (
                  <GroupRow
                    label="Account"
                    value={account?.name ?? "Pick one"}
                    acts
                    onPress={() => setSheet("account")}
                  />
                ) : null}
              </RowGroup>
              {service && !accounts.length ? (
                <Notice
                  message={`${kindNames[kind]} isn’t connected on ${computer?.name ?? "that computer"}. Add its account there, under Automations. Keys are never typed on a phone.`}
                  className="mx-3 mt-2"
                />
              ) : null}
              {kind === "slack_trigger" && accounts.length ? (
                <Text size="meta" tone="muted" className="px-4 pt-1">
                  The account needs an app-level token too, which is added on the computer.
                </Text>
              ) : null}
            </Part>
            {kind === "schedule" ? (
              <View className="gap-2">
                <SchedulePicker
                  value={form.schedule}
                  onChange={(schedule) => change({ schedule })}
                />
                {next.length ? (
                  <View className="gap-1 px-4">
                    <Text
                      size="meta"
                      weight="medium"
                      tone="muted"
                    >{`Next runs, ${form.timezone}`}</Text>
                    {next.map((text) => (
                      <Text key={text} size="meta" tone="muted" className="tabular-nums">
                        {text}
                      </Text>
                    ))}
                  </View>
                ) : null}
              </View>
            ) : (
              <View className="gap-3 px-3">
                {startFields[kind]
                  .filter((field) => !field.only || field.only === form.event)
                  .map((field) => (
                    <Field
                      key={`${kind} ${field.id}`}
                      label={field.label}
                      hint={field.hint}
                      placeholder={field.placeholder}
                      multiline={field.many}
                      value={form.values[field.id] ?? ""}
                      onChangeText={(text) =>
                        change({ values: { ...form.values, [field.id]: text } })
                      }
                      autoCapitalize="none"
                      autoCorrect={false}
                      spellCheck={false}
                    />
                  ))}
              </View>
            )}
            <Part title="What happens then">
              <View className="gap-3 px-3">
                <Field
                  multiline
                  label="What should the agent do?"
                  hint={kind === "schedule" ? undefined : "Misty tells it what happened too."}
                  value={form.prompt}
                  onChangeText={(prompt) => change({ prompt })}
                  className="min-h-28"
                />
                <Field
                  label="Name"
                  placeholder={suggested || "Morning summary"}
                  value={form.name}
                  onChangeText={(name) => change({ name })}
                />
              </View>
              <RowGroup note="It works in a chat and on a branch of its own, and asks before it changes something.">
                <GroupRow
                  icon={Folder}
                  label="Folder"
                  value={folder?.name ?? "Ask me each time"}
                  acts
                  onPress={() => setSheet("folder")}
                />
              </RowGroup>
            </Part>
          </FormBody>
        )}
      </AskedPage>
      <ActionSheet
        open={sheet === "kind"}
        onClose={close}
        label="Starts from"
        // The filters of one service mean nothing to another.
        rows={kinds.map((item) => ({
          label: kindNames[item],
          icon: kindIcons[item],
          selected: item === kind,
          onPress: () =>
            change({
              kind: item,
              event: item === "schedule" ? "" : triggerEvents[item][0],
              account: undefined,
              values: item === kind ? form.values : {},
            }),
        }))}
      />
      <ActionSheet
        open={sheet === "event"}
        onClose={close}
        label="What happens"
        rows={
          kind === "schedule"
            ? []
            : events.map((event) => ({
                label: eventName(kind, event),
                selected: event === form.event,
                onPress: () => change({ event }),
              }))
        }
      />
      <ActionSheet
        open={sheet === "account"}
        onClose={close}
        label="Account"
        rows={accounts.map((item) => ({
          label: item.name,
          selected: item.id === account?.id,
          onPress: () => change({ account: item.id }),
        }))}
      />
      <ActionSheet
        open={sheet === "folder"}
        onClose={close}
        label="Folder"
        rows={[
          {
            label: "Ask me each time",
            selected: !folder,
            onPress: () => change({ folder: undefined }),
          },
          ...folders.map((item) => ({
            label: item.name,
            icon: Folder,
            selected: item.path === folder?.path,
            onPress: () => change({ folder: item.path }),
          })),
        ]}
      />
    </>
  );
}
