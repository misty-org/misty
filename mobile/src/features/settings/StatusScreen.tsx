import {
  ActionSheet,
  BottomSheet,
  Button,
  ChoiceRow,
  Field,
  GroupRow,
  Icon,
  Notice,
  Press,
  RowGroup,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Clock, SmilePlus } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useAttempt } from "@/features/account/useAttempt";
import { showingNames } from "@/features/account/words";
import { EmojiChoice } from "@/features/spaces/chats/EmojiChoice";
import { clock, isSameDay } from "@/features/spaces/chats/time";
import { client, useAccount } from "@/state/accountStore";
import type { Showing, Status } from "@/state/accountTypes";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

type ClearAfter = "never" | "30m" | "1h" | "4h" | "today";
const clearNames: Record<ClearAfter, string> = {
  never: "Don't clear",
  "30m": "In 30 minutes",
  "1h": "In 1 hour",
  "4h": "In 4 hours",
  today: "Today",
};
const hour = 60 * 60_000;
function clearsAt(after: ClearAfter) {
  if (after === "never") return undefined;
  if (after === "today") return new Date().setHours(23, 59, 59, 0);
  return Date.now() + { "30m": hour / 2, "1h": hour, "4h": 4 * hour }[after];
}

/** How the person shows to others in their Spaces, and what they are up to. */
export function StatusScreen({ navigation }: NativeStackScreenProps<Pages, "Status">) {
  const status = useAccount((state) => state.status);
  const [text, setText] = useState(status.text);
  const [emoji, setEmoji] = useState(status.emoji);
  const [after, setAfter] = useState<ClearAfter>("never");
  const [picking, setPicking] = useState<"emoji" | "after">();
  const { busy, problem, attempt } = useAttempt();

  // It shows at once and goes back if the server refuses.
  const save = (next: Status) =>
    attempt(async () => {
      useAccount.setState({ status: next });
      try {
        await client.setStatus(next, status);
      } catch (error) {
        useAccount.setState({ status });
        throw error;
      }
    });
  const typed = text.trim();
  const worded = Boolean(typed || emoji);
  const changed = typed !== status.text || emoji !== status.emoji || (worded && after !== "never");
  const lines: Record<Showing, string | undefined> = {
    online: undefined,
    dnd: "Shown to others as busy",
    invisible: "Shown to others as offline",
  };
  return (
    <SettingsPage title="Status" onBack={navigation.goBack}>
      {problem ? <Notice tone="error" className="mx-3" message={problem} /> : null}
      <RowGroup>
        {(["online", "dnd", "invisible"] as const).map((showing) => (
          <ChoiceRow
            key={showing}
            label={showingNames[showing]}
            line={lines[showing]}
            selected={status.showing === showing}
            onPress={() => void save({ ...status, showing })}
          />
        ))}
      </RowGroup>
      <View className="gap-3">
        <View className="flex-row items-start gap-2 px-3">
          <Press
            accessibilityLabel={emoji ? `Emoji, ${emoji}` : "Add an emoji"}
            wash="rounded-lg bg-control-active"
            // Beside the field, under its label.
            className="mt-[26px] size-[49.5px] items-center justify-center rounded-lg bg-row-active"
            onPress={() => setPicking("emoji")}
          >
            {emoji ? (
              <Text allowFontScaling={false} className="text-[24px] leading-[32px]">
                {emoji}
              </Text>
            ) : (
              <Icon icon={SmilePlus} color="cream-muted" />
            )}
          </Press>
          <View className="min-w-0 flex-1">
            <Field
              label="Custom status"
              placeholder="What are you up to?"
              value={text}
              onChangeText={setText}
              maxLength={128}
              returnKeyType="done"
              hint={
                status.clearsAt && typed === status.text && emoji === status.emoji
                  ? `Clears ${isSameDay(status.clearsAt, Date.now()) ? "at" : "tomorrow at"} ${clock(status.clearsAt)}`
                  : undefined
              }
            />
          </View>
        </View>
        <RowGroup>
          <GroupRow
            label="Clear after"
            icon={Clock}
            value={clearNames[after]}
            disabled={!worded}
            onPress={() => setPicking("after")}
          />
        </RowGroup>
        <View className="flex-row justify-end gap-2 px-3">
          {status.text || status.emoji ? (
            <Button
              size="lg"
              variant="quiet"
              label="Clear"
              disabled={busy}
              onPress={() => {
                setText("");
                setEmoji(undefined);
                setAfter("never");
                void save({ showing: status.showing, text: "" });
              }}
            />
          ) : null}
          <Button
            size="lg"
            variant="primary"
            label="Save"
            busy={busy}
            disabled={!changed}
            onPress={() =>
              void save({
                ...status,
                text: typed,
                emoji,
                clearsAt: worded ? clearsAt(after) : undefined,
              }).then((done) => done && setAfter("never"))
            }
          />
        </View>
      </View>
      <ActionSheet
        open={picking === "after"}
        onClose={() => setPicking(undefined)}
        label="Clear after"
        rows={(Object.keys(clearNames) as ClearAfter[]).map((value) => ({
          label: clearNames[value],
          selected: after === value,
          onPress: () => setAfter(value),
        }))}
      />
      <BottomSheet
        full
        open={picking === "emoji"}
        onClose={() => setPicking(undefined)}
        label="Emoji"
        footer={
          emoji ? (
            <Button
              size="lg"
              label="Remove emoji"
              className="mx-3 mt-2"
              onPress={() => {
                setEmoji(undefined);
                setPicking(undefined);
              }}
            />
          ) : undefined
        }
      >
        <EmojiChoice
          onPick={(next) => {
            setEmoji(next);
            setPicking(undefined);
          }}
        />
      </BottomSheet>
    </SettingsPage>
  );
}
