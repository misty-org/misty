import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { formatDollarsCents, formatWorkingTime } from "@misty/work/bots/bot_card_words";
import { Badge, BottomSheet, Button, GroupRow, Notice, permissionModeLabel, RowGroup, Spinner, Text } from "@misty/ui-native";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";
import { useLoaded } from "@/model/loaded";
import { phoneWord } from "@/shell/this_phone";

/** The cards a Bot had before. Going back to one signs it again as the newest. */
export function CardHistorySheet({ bot, open, onClose }: { bot: SignedBotRecord; open: boolean; onClose: () => void }) {
  const { answer: versions, problem: missing, reload } = useLoaded(open ? `${bot.id} ${bot.card_version}` : "", () => useBots.getState().loadCardVersions(bot.id));
  const { doing, problem, run } = useDoing();
  return (
    <BottomSheet full open={open} onClose={onClose} title="Card history">
      <View className="gap-3 pb-4">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        {missing ? (
          <Notice tone="error" message={missing} action={{ label: "Try again", onPress: reload }} className="mx-3" />
        ) : !versions ? (
          <View className="items-center py-8"><Spinner label="Opening the card history" /></View>
        ) : versions.length ? (
          <RowGroup note={`Restoring a card confirms it with this ${phoneWord} and saves it as a new version.`}>
            {versions.slice(0, 20).map((version) => (
              <GroupRow
                key={version.id}
                label={`Version ${version.card_version}`}
                line={[
                  new Date(version.created_at).toLocaleString(),
                  [permissionModeLabel(version.card.permission_mode), formatWorkingTime(version.card.daily_minutes_limit), formatDollarsCents(version.card.daily_usd_limit_cents)].filter(Boolean).join(", "),
                ].join("\n")}
                lines={3}
                end={
                  version.card_version === bot.card_version ? (
                    <Badge label="Current" tone="green" />
                  ) : (
                    <Button
                      size="sm"
                      label="Restore"
                      busy={doing === version.id}
                      disabled={Boolean(doing)}
                      onPress={() =>
                        void run(version.id, async () => {
                          await useBots.getState().restoreCardVersion(bot, version);
                          onClose();
                        })
                      }
                    />
                  )
                }
              />
            ))}
          </RowGroup>
        ) : (
          <Text tone="muted" className="px-4">No previous card versions yet.</Text>
        )}
      </View>
    </BottomSheet>
  );
}
