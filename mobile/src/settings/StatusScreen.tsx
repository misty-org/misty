import { ActionSheet, Button, ChoiceRow, Field, GroupRow, Notice, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Clock } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useAttempt } from "@/account/use_attempt";
import { showingNames } from "@/account/words";
import { clock, isSameDay } from "@/chats/time";
import { client, useAccount } from "@/model/account_store";
import type { Showing, Status } from "@/model/account_types";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

type ClearAfter = "never" | "1h" | "4h" | "today";
const clearNames: Record<ClearAfter, string> = { never: "Don't clear", "1h": "In 1 hour", "4h": "In 4 hours", today: "Today" };
const hour = 60 * 60_000;
function clearsAt(after: ClearAfter) {
  if (after === "never") return undefined;
  if (after === "today") return new Date().setHours(23, 59, 59, 0);
  return Date.now() + (after === "1h" ? hour : 4 * hour);
}

/** How the person shows to others in their Spaces, and what they are up to. */
export function StatusScreen({ navigation }: NativeStackScreenProps<Pages, "Status">) {
  const status = useAccount((state) => state.status);
  const [text, setText] = useState(status.text);
  const [after, setAfter] = useState<ClearAfter>("never");
  const [picking, setPicking] = useState(false);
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
  const changed = typed !== status.text || (Boolean(typed) && after !== "never");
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
          <ChoiceRow key={showing} label={showingNames[showing]} line={lines[showing]} selected={status.showing === showing} onPress={() => void save({ ...status, showing })} />
        ))}
      </RowGroup>
      <View className="gap-3">
        <View className="px-3">
          <Field
            label="Custom status"
            placeholder="What are you up to?"
            value={text}
            onChangeText={setText}
            maxLength={128}
            returnKeyType="done"
            hint={status.clearsAt && typed === status.text ? `Clears ${isSameDay(status.clearsAt, Date.now()) ? "at" : "tomorrow at"} ${clock(status.clearsAt)}` : undefined}
          />
        </View>
        <RowGroup>
          <GroupRow label="Clear after" icon={Clock} value={clearNames[after]} disabled={!typed} onPress={() => setPicking(true)} />
        </RowGroup>
        <View className="flex-row justify-end gap-2 px-3">
          {status.text ? (
            <Button
              size="lg"
              variant="quiet"
              label="Clear"
              disabled={busy}
              onPress={() => {
                setText("");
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
            onPress={() => void save({ ...status, text: typed, clearsAt: typed ? clearsAt(after) : undefined }).then((done) => done && setAfter("never"))}
          />
        </View>
      </View>
      <ActionSheet
        open={picking}
        onClose={() => setPicking(false)}
        label="Clear after"
        rows={(Object.keys(clearNames) as ClearAfter[]).map((value) => ({ label: clearNames[value], selected: after === value, onPress: () => setAfter(value) }))}
      />
    </SettingsPage>
  );
}
