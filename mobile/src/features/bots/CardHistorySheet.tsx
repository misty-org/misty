import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { formatDollarsCents, formatWorkingTime } from "@misty/agent-kit/bots/botCardWords";
import {
  Badge,
  BottomSheet,
  Button,
  GroupRow,
  Notice,
  RowGroup,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useLoaded } from "@/state/loaded";
import { modeNames } from "./modeNames";

/** The cards a Bot had before. Going back to one signs it again as the newest. */
export function CardHistorySheet({
  bot,
  open,
  onClose,
}: {
  bot: SignedBotRecord;
  open: boolean;
  onClose: () => void;
}) {
  const {
    answer: versions,
    problem: missing,
    reload,
  } = useLoaded(open ? `${bot.id} ${bot.card_version}` : "", () =>
    useBots.getState().loadCardVersions(bot.id),
  );
  const { doing, problem, run } = useDoing();
  return (
    <BottomSheet full open={open} onClose={onClose} title="Earlier versions">
      <View className="gap-3 pb-4">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        {missing ? (
          <Notice
            tone="error"
            message={missing}
            action={{ label: "Try again", onPress: reload }}
            className="mx-3"
          />
        ) : !versions ? (
          <View className="items-center py-8">
            <Spinner label="Opening the earlier versions" />
          </View>
        ) : versions.length ? (
          <RowGroup note="Going back to one saves it as the newest. One that lets the Bot do more has to be confirmed.">
            {versions.slice(0, 20).map((version) => (
              <GroupRow
                key={version.id}
                label={`Version ${version.card_version}`}
                line={[
                  new Date(version.created_at).toLocaleString(),
                  [
                    modeNames[version.card.permission_mode],
                    formatWorkingTime(version.card.daily_minutes_limit),
                    formatDollarsCents(version.card.daily_usd_limit_cents),
                  ]
                    .filter(Boolean)
                    .join(", "),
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
          <Text tone="muted" className="px-4">
            No earlier versions yet.
          </Text>
        )}
      </View>
    </BottomSheet>
  );
}
