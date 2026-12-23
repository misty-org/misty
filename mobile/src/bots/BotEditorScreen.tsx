import { folderProblem, movedBot, type BotRecord } from "@misty/work/bots/bot_identity";
import { BOT_PROVIDERS, providerName, providerProblem, providerState } from "@misty/work/bots/provider_status";
import { ActionSheet, BOT_SPRITES, BotIcon, BottomSheet, Button, ButtonPair, ChoiceTile, ConfirmSheet, Field, FormBody, GroupRow, Mark, Notice, OptionRow, PageHeader, RowGroup, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Bot, Monitor, Trash2 } from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { newBot, useBots } from "@/model/bot_store";
import { useStore } from "@/model/store";
import type { Pages } from "@/shell/pages";

/** Makes a Bot, or changes how one is set up, down to the computer it runs on. */
export function BotEditorScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotEditor">) {
  const before = useBots((state) => state.bots.find((item) => item.botId === route.params?.id));
  const [bot, setBot] = useState<BotRecord>(() => before ?? { ...newBot(), avatar: BOT_SPRITES[0]?.id ?? null });
  const [sheet, setSheet] = useState<"computer" | "agent" | "delete">();
  const { doing, problem, run } = useDoing();
  const computers = useStore((state) => state.computers);
  const computer = computers.find((item) => item.id === bot.deviceId);
  const online = Boolean(computer?.online);
  const agents = useBots((state) => state.providers[bot.deviceId]);
  const change = (edit: Partial<BotRecord>) => setBot((now) => ({ ...now, ...edit }));
  const close = () => setSheet(undefined);
  useEffect(() => {
    if (online) void useBots.getState().probe(bot.deviceId).catch(() => undefined);
  }, [bot.deviceId, online]);

  const name = computer?.name ?? bot.deviceName;
  const agent = agents?.find((item) => item.id === bot.provider);
  const wrongFolder = folderProblem(bot.locationOverride ?? "");
  const moves = before && before.deviceId !== bot.deviceId;
  const save = () =>
    void run("save", async () => {
      await useBots.getState().save({
        ...bot,
        name: bot.name.trim(),
        model: bot.model.trim(),
        instructions: bot.instructions.trim(),
        locationOverride: bot.locationOverride?.trim() || null,
      });
      if (before) navigation.goBack();
      else navigation.replace("Conversation", { id: bot.sessionId });
    });
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={before ? "Edit Bot" : "New Bot"} onBack={navigation.goBack} />
      <FormBody
        contentStyle={{ paddingBottom: 18, gap: 18 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} /> : null}
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Cancel" disabled={Boolean(doing)} onPress={navigation.goBack} />
              <Button size="lg" variant="primary" label={before ? "Save" : "Create Bot"} busy={doing === "save"} disabled={!bot.name.trim() || !computer || Boolean(wrongFolder)} onPress={save} />
            </ButtonPair>
          </>
        }
      >
        <View className="gap-1.5 pt-4">
          <View className="items-center pb-2"><BotIcon variant={bot.avatar ?? undefined} seed={bot.botId} size={72} state="working" /></View>
          <View accessibilityRole="radiogroup" accessibilityLabel="Look" className="flex-row flex-wrap justify-center px-2">
            {BOT_SPRITES.map(({ id }) => (
              <ChoiceTile key={id} label={id.replaceAll("-", " ")} selected={id === bot.avatar} onPress={() => change({ avatar: id })}>
                <BotIcon variant={id} seed={id} size={30} />
              </ChoiceTile>
            ))}
          </View>
        </View>
        <View className="px-3"><Field label="Name" value={bot.name} maxLength={80} returnKeyType="done" onChangeText={(value) => change({ name: value })} /></View>
        {computers.length ? null : <Notice message="A Bot runs on one of your computers. Sign in to Misty on one first." className="mx-3" />}
        <RowGroup note={moves ? `${bot.name || "The Bot"} moves to ${name} with its thread and schedules. It works in that computer’s own folder there.` : undefined}>
          <GroupRow icon={Monitor} label="Computer" value={computer ? `${name}${online ? "" : ", offline"}` : "Pick one"} onPress={() => setSheet("computer")} />
          <GroupRow icon={Bot} label="Agent" value={[providerName(bot.provider), online && agent && providerState(agent).label].filter(Boolean).join(", ")} onPress={() => setSheet("agent")} />
        </RowGroup>
        {online && providerProblem(agent, bot.provider, name) ? <Notice message={providerProblem(agent, bot.provider, name)!} className="mx-3" /> : null}
        <View className="gap-4 px-3">
          <Field multiline label="Instructions" hint="What it looks after, how it writes, and what it must never do." value={bot.instructions} onChangeText={(value) => change({ instructions: value })} className="min-h-28" />
          <Field label="Model" autoCapitalize="none" autoCorrect={false} hint={`Empty uses what ${providerName(bot.provider)} picks.`} value={bot.model} onChangeText={(value) => change({ model: value })} />
          <Field
            label="Folder"
            autoCapitalize="none"
            autoCorrect={false}
            editable={online}
            hint={online ? `A folder on ${name}. Empty uses that computer’s own.` : `Only ${name} knows its folders. You can set this when it’s awake.`}
            error={wrongFolder}
            value={bot.locationOverride ?? ""}
            onChangeText={(value) => change({ locationOverride: value })}
          />
        </View>
        {before ? <RowGroup><GroupRow icon={Trash2} label="Delete Bot" danger acts onPress={() => setSheet("delete")} /></RowGroup> : null}
      </FormBody>
      <ActionSheet
        open={sheet === "computer"}
        onClose={close}
        label="Computer"
        rows={computers.map((item) => ({
          label: item.name,
          detail: item.online ? undefined : "Offline",
          selected: item.id === bot.deviceId,
          onPress: () => setBot(before?.deviceId === item.id ? { ...bot, deviceId: item.id, deviceName: item.name, locationOverride: before.locationOverride } : movedBot(bot, item)),
        }))}
      />
      <BottomSheet open={sheet === "agent"} onClose={close} title="Agent">
        {online ? null : <Notice message={`${name} is asleep or offline, so Misty can’t check which agents are signed in there.`} className="mx-3 mb-2" />}
        <SectionHeading title={`On ${name || "its computer"}`} />
        <View accessibilityRole="radiogroup" accessibilityLabel="Agent" className="pb-2">
          {BOT_PROVIDERS.map(({ id, name: label }) => {
            const status = online ? agents?.find((item) => item.id === id) : undefined;
            return (
              <OptionRow
                key={id}
                label={label}
                detail={status && providerState(status).label}
                mark={<Mark of={`engine:${id}`} />}
                selected={id === bot.provider}
                onPress={() => {
                  // A model belongs to its agent.
                  if (id !== bot.provider) change({ provider: id, model: "" });
                  close();
                }}
              />
            );
          })}
        </View>
      </BottomSheet>
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={close}
        title={`Delete ${bot.name}?`}
        body="Its schedules stop and its thread is no longer listed. Files it made stay on its computer."
        confirm="Delete"
        danger
        onConfirm={async () => {
          if (before) await useBots.getState().remove(before);
          navigation.popTo("Home");
        }}
      />
    </View>
  );
}
