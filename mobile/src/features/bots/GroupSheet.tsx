import type { BotGroupRecord } from "@misty/agent-kit/bots/botExchangeTypes";
import {
  BottomSheet,
  Button,
  ButtonPair,
  Field,
  Notice,
  OptionRow,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { BotFace } from "./BotRow";

const [fewest, most] = [2, 10];

/** A new group of my own Bots, or one to change. Nobody else sees it. */
export function GroupSheet({
  group,
  open,
  onClose,
  onSaved,
}: {
  group?: BotGroupRecord;
  open: boolean;
  onClose: () => void;
  onSaved?: (group: BotGroupRecord) => void;
}) {
  const bots = useBots((state) => state.bots);
  const mine = bots.filter((bot) => !bot.disabled_at || group?.bot_ids.includes(bot.id));
  const [name, setName] = useState(group?.name ?? "");
  const [picked, setPicked] = useState<string[]>(group?.bot_ids ?? []);
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setName(group?.name ?? "");
      setPicked(group?.bot_ids ?? []);
      setProblem(undefined);
    }
  }
  const save = () =>
    run("save", async () => {
      const saved = await useBots
        .getState()
        .saveGroup({ name: name.trim(), botIds: picked }, group);
      onClose();
      onSaved?.(saved);
    });
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title={group ? "Edit group" : "New Bot group"}
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button
            size="lg"
            variant="quiet"
            label="Cancel"
            disabled={Boolean(doing)}
            onPress={onClose}
          />
          <Button
            size="lg"
            variant="primary"
            label={group ? "Save" : "Create group"}
            busy={Boolean(doing)}
            disabled={!name.trim() || picked.length < fewest || picked.length > most}
            onPress={() => void save()}
          />
        </ButtonPair>
      }
    >
      <View className="gap-4 pb-4">
        <View className="gap-3 px-3">
          {problem ? <Notice tone="error" message={problem} /> : null}
          <Field label="Name" value={name} maxLength={80} onChangeText={setName} />
        </View>
        <View className="gap-1">
          <SectionHeading title="Bots" count={picked.length} />
          <Text
            size="meta"
            tone="muted"
            className="px-4 pb-1"
          >{`Private to you. Pick ${fewest} to ${most} of your own Bots to work together.`}</Text>
          {mine.map((bot) => {
            const on = picked.includes(bot.id);
            return (
              <OptionRow
                key={bot.id}
                many
                label={bot.name}
                mark={<BotFace bot={bot} />}
                selected={on}
                disabled={!on && picked.length >= most}
                onPress={() =>
                  setPicked(on ? picked.filter((id) => id !== bot.id) : [...picked, bot.id])
                }
              />
            );
          })}
          {mine.length < fewest ? (
            <Text size="meta" tone="muted" className="px-4">
              You need at least two Bots for a group.
            </Text>
          ) : null}
        </View>
      </View>
    </BottomSheet>
  );
}
